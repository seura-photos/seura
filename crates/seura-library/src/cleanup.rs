//! Clean up (CLN-1 to CLN-4): removing edit files from a folder, the whole
//! library, or only those whose photos are gone. Edit files go to the
//! Recycle Bin or Trash, never deleted for good (CLAUDE.md rule 5), and
//! nothing else beside the photos is ever touched: only files named like an
//! edit file, `<photo>.seura.json`. Photos are never touched (rule 1).
//!
//! As Delete does (BRW-9), an edit file in a read-only folder, on a drive
//! with no Recycle Bin, or where macOS refuses Seura the Trash (#112) is left
//! as it is, and the report says so. An edit file that's only in the cloud
//! is read first, which downloads it, so it reaches the Recycle Bin like the
//! others rather than only the service's own deleted items (Nevada,
//! 2026-12-04). One on a drive that isn't connected (LIB-6) is left too.
//!
//! The disk is read without holding the index's lock, so browsing goes on
//! meanwhile.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use seura_edit::edit_file_path;

use crate::index::{EditFileState, Filter, FolderId, Index, PhotoId, Scope};
use crate::platform::{can_add_files, has_trash, is_placeholder, is_skipped, trash_refused};

/// What every edit file's name ends with (edit format, "Files").
const EDIT_FILE_SUFFIX: &str = ".seura.json";

/// Which edit files Clean up looks at (CLN-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanupScope {
    /// The edit files in a library folder, and in its subfolders if asked,
    /// orphans included.
    Folder { folder: PathBuf, subfolders: bool },
    /// Every edit file in the library, orphans included.
    Library,
    /// Edit files anywhere in the library whose photo is gone: no file of
    /// the name they're for is beside them. Often in folders with no photos
    /// left, which the index doesn't have.
    Orphans,
}

/// An edit file Clean up would remove.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    path: PathBuf,
    /// The photo it belongs to; `None` for an orphan.
    photo: Option<PhotoId>,
}

/// What Clean up would remove, for the preview (CLN-3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPreview {
    /// Every edit file that would go, orphans included.
    pub edit_files: usize,
    /// Of those, the ones whose photo is gone.
    pub orphans: usize,
    /// Edit files on drives that aren't connected, which would be left:
    /// not in `edit_files`. Orphans there aren't known, so aren't counted.
    pub not_connected: usize,
    /// Their size in bytes.
    pub size: u64,
    /// Photos that would lose edits, tags or a rating.
    pub photos_losing: usize,
    /// Of those, the ones with edits, to export first.
    pub edited: Vec<PhotoId>,
}

/// Why an edit file wasn't removed. It's where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanupProblem {
    /// Its folder is read-only (TAG-7).
    ReadOnly,
    /// Its drive has no Recycle Bin, such as a USB stick or a network share.
    NoTrash,
    /// On the Mac, it's in a file provider's folder, such as OneDrive's,
    /// where macOS refuses to move it to the Trash for Seura (#112).
    FileProvider,
    /// Its drive isn't connected (LIB-6).
    NotConnected,
    /// It couldn't be downloaded, or the system didn't move it, with its
    /// reason when it gave one.
    Failed(String),
}

/// What Clean up did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Edit files moved to the Recycle Bin or Trash.
    pub removed: usize,
    /// Of those, the ones that belonged to a photo in the library.
    pub photos: usize,
    /// Edit files left where they were, and why.
    pub left: Vec<(PathBuf, CleanupProblem)>,
}

/// Whether `name` is an edit file's name, and if so, the photo's name.
fn photo_name(name: &str) -> Option<&str> {
    name.strip_suffix(EDIT_FILE_SUFFIX)
        .filter(|photo| !photo.is_empty())
}

/// What a scope covers, taken from the index at one moment, so the disk can
/// be read without its lock.
struct Plan {
    /// The library folders.
    roots: Vec<PathBuf>,
    /// The folders to look for orphans in, and whether in their subfolders.
    starts: Vec<(PathBuf, bool)>,
    /// The photos covered: none when only orphans are.
    photos: Vec<Covered>,
    /// The indexed folders that are read-only (TAG-7), or aren't.
    read_only: HashMap<PathBuf, bool>,
}

/// A photo a scope covers, as the index has it.
struct Covered {
    id: PhotoId,
    edit_file: PathBuf,
    state: EditFileState,
    size: u64,
    /// It has edits, tags or a rating, or its edit file can't be read.
    loses: bool,
}

impl Plan {
    /// The library folder a path is in.
    fn root(&self, path: &Path) -> Option<&Path> {
        self.roots
            .iter()
            .find(|root| path.starts_with(root))
            .map(PathBuf::as_path)
    }

    /// The library folders whose drives are connected now.
    fn connected(&self) -> HashSet<&Path> {
        self.roots
            .iter()
            .filter(|root| root.is_dir())
            .map(PathBuf::as_path)
            .collect()
    }

    /// Why an edit file can't be seen: its drive went, or the system says
    /// so. `None` when it's simply not there any more.
    fn why_unseen(&self, path: &Path, error: &io::Error) -> Option<CleanupProblem> {
        if !self.root(path).is_some_and(Path::is_dir) {
            Some(CleanupProblem::NotConnected)
        } else if error.kind() == io::ErrorKind::NotFound {
            None
        } else {
            Some(CleanupProblem::Failed(error.to_string()))
        }
    }

    /// The orphans in the folders covered, as they are on disk now. Folders
    /// the scan passes over, such as hidden ones, aren't looked in.
    fn orphans(&self) -> Vec<(PathBuf, u64)> {
        let mut orphans = Vec::new();
        for (start, subfolders) in &self.starts {
            let mut pending = vec![start.clone()];
            while let Some(folder) = pending.pop() {
                let inside = orphans_in(&folder, &mut orphans);
                if *subfolders {
                    pending.extend(inside);
                }
            }
        }
        orphans
    }
}

impl Index {
    /// The folder chosen, as the index spells it, or another way to the same
    /// folder, such as macOS's /var for /private/var. `None` unless it's a
    /// library folder or inside one: never one above them, or beside them.
    fn cleanup_folder(&self, folder: &Path) -> Option<PathBuf> {
        let inside = |folder: &Path| self.roots().iter().any(|root| folder.starts_with(root));
        let indexed = |folder: &Path| {
            inside(folder)
                && self
                    .folders()
                    .any(|(_, other)| other.path.starts_with(folder))
        };
        if indexed(folder) {
            return Some(folder.to_path_buf());
        }
        crate::index::normalize(folder)
            .ok()
            .filter(|folder| inside(folder))
            .or_else(|| inside(folder).then(|| folder.to_path_buf()))
    }

    fn cleanup_plan(&self, scope: &CleanupScope) -> Plan {
        let starts: Vec<(PathBuf, bool)> = match scope {
            CleanupScope::Folder { folder, subfolders } => self
                .cleanup_folder(folder)
                .map(|folder| (folder, *subfolders))
                .into_iter()
                .collect(),
            CleanupScope::Library | CleanupScope::Orphans => self
                .roots()
                .iter()
                .map(|root| (root.clone(), true))
                .collect(),
        };
        let mut photos = Vec::new();
        let mut read_only = HashMap::new();
        // Matched by path: a folder whose photos are all in its subfolders
        // may not be the one that has them.
        let covered: Vec<FolderId> = self
            .folders()
            .filter(|(_, folder)| {
                starts.iter().any(|(start, subfolders)| {
                    folder.path == *start || (*subfolders && folder.path.starts_with(start))
                })
            })
            .map(|(id, _)| id)
            .collect();
        for id in covered {
            if let Some(folder) = self.folder(id) {
                read_only.insert(folder.path.clone(), folder.read_only);
            }
            if *scope == CleanupScope::Orphans {
                continue;
            }
            for id in self.query(Scope::Folder(id), &Filter::default()) {
                let (Some(photo), Some(path)) = (self.photo(id), self.path(id)) else {
                    continue;
                };
                photos.push(Covered {
                    id,
                    edit_file: edit_file_path(&path),
                    state: photo.edit_file,
                    size: photo.edit_file_stamp.map_or(0, |(size, _)| size),
                    loses: matches!(
                        photo.edit_file,
                        EditFileState::Read { edited: true } | EditFileState::Unreadable
                    ) || photo.rating > 0
                        || !photo.tags.is_empty(),
                });
            }
        }
        Plan {
            roots: self.roots().to_vec(),
            starts,
            photos,
            read_only,
        }
    }

    /// What Clean up would remove: photos' edit files from the index, and
    /// orphans, which aren't in it, from the disk.
    pub fn cleanup_preview(index: &RwLock<Index>, scope: &CleanupScope) -> CleanupPreview {
        let plan = index.read().expect("index lock").cleanup_plan(scope);
        let connected = plan.connected();
        let mut preview = CleanupPreview::default();
        for photo in &plan.photos {
            if photo.state == EditFileState::None {
                continue;
            }
            if !plan
                .root(&photo.edit_file)
                .is_some_and(|root| connected.contains(root))
            {
                preview.not_connected += 1;
                continue;
            }
            preview.edit_files += 1;
            preview.size += photo.size;
            if photo.loses {
                preview.photos_losing += 1;
            }
            if photo.state == (EditFileState::Read { edited: true }) {
                preview.edited.push(photo.id);
            }
        }
        for (_, size) in plan.orphans() {
            preview.edit_files += 1;
            preview.orphans += 1;
            preview.size += size;
        }
        preview
    }

    /// Moves the edit files a scope covers to the Recycle Bin or Trash with
    /// `trash_all`, in one operation, then records the photos that lost
    /// theirs as having none. What's still there afterwards wasn't removed,
    /// whatever the system said.
    pub fn clean_up(
        index: &RwLock<Index>,
        scope: &CleanupScope,
        trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>,
    ) -> CleanupReport {
        Self::clean_up_with(index, scope, &has_trash, trash_all)
    }

    /// As `clean_up`, with `has_trash` saying whether a drive has a Recycle
    /// Bin or Trash, for tests.
    pub(crate) fn clean_up_with(
        index: &RwLock<Index>,
        scope: &CleanupScope,
        has_trash: &dyn Fn(&Path) -> bool,
        trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>,
    ) -> CleanupReport {
        let mut report = CleanupReport::default();
        let plan = index.read().expect("index lock").cleanup_plan(scope);

        // As they are on disk now: a photo's edit file goes if it's there,
        // whatever the index last read.
        let connected = plan.connected();
        let mut targets = Vec::new();
        for photo in &plan.photos {
            let here = plan
                .root(&photo.edit_file)
                .is_some_and(|root| connected.contains(root));
            let problem = if here {
                match fs::symlink_metadata(&photo.edit_file) {
                    Ok(metadata) => {
                        if metadata.is_file() {
                            targets.push(Target {
                                path: photo.edit_file.clone(),
                                photo: Some(photo.id),
                            });
                        }
                        None
                    }
                    Err(error) => plan.why_unseen(&photo.edit_file, &error),
                }
            } else {
                Some(CleanupProblem::NotConnected)
            };
            // Only of one the index knows is there.
            if let Some(problem) = problem
                && photo.state != EditFileState::None
            {
                report.left.push((photo.edit_file.clone(), problem));
            }
        }
        targets.extend(
            plan.orphans()
                .into_iter()
                .map(|(path, _)| Target { path, photo: None }),
        );

        let mut chosen = Vec::new();
        // Each asked once per folder.
        let mut read_only = plan.read_only.clone();
        let mut trash_for: HashMap<PathBuf, bool> = HashMap::new();
        for target in targets {
            // Never anything but an edit file, whatever listed it.
            let named_right = target
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(photo_name)
                .is_some();
            if !named_right {
                continue;
            }
            let folder = target.path.parent().unwrap_or(&target.path).to_path_buf();
            if *read_only
                .entry(folder.clone())
                .or_insert_with(|| !can_add_files(&folder))
            {
                report.left.push((target.path, CleanupProblem::ReadOnly));
                continue;
            }
            if !*trash_for
                .entry(folder.clone())
                .or_insert_with(|| has_trash(&folder))
            {
                report.left.push((target.path, CleanupProblem::NoTrash));
                continue;
            }
            if trash_refused(&target.path) {
                report
                    .left
                    .push((target.path, CleanupProblem::FileProvider));
                continue;
            }
            // As it is now: one only in the cloud is downloaded first.
            match fs::symlink_metadata(&target.path) {
                Ok(metadata) if is_placeholder(&metadata) => match fs::read(&target.path) {
                    Ok(_) => chosen.push(target),
                    Err(error) => report
                        .left
                        .push((target.path, CleanupProblem::Failed(error.to_string()))),
                },
                Ok(metadata) if metadata.is_file() => chosen.push(target),
                // No longer a file: nothing to do.
                Ok(_) => {}
                Err(error) => {
                    if let Some(problem) = plan.why_unseen(&target.path, &error) {
                        report.left.push((target.path, problem));
                    }
                }
            }
        }
        if chosen.is_empty() {
            return report;
        }

        let paths: Vec<PathBuf> = chosen.iter().map(|target| target.path.clone()).collect();
        let result = trash_all(&paths);

        let mut gone = Vec::new();
        for target in chosen {
            let problem = match fs::symlink_metadata(&target.path) {
                // The system's words, when it said why; empty when it
                // reported success but left the file where it was.
                Ok(_) => Some(CleanupProblem::Failed(match &result {
                    Err(error) => error.to_string(),
                    Ok(()) => String::new(),
                })),
                // Not there because its drive went isn't removed.
                Err(error) => plan.why_unseen(&target.path, &error),
            };
            match problem {
                Some(problem) => report.left.push((target.path, problem)),
                None => {
                    report.removed += 1;
                    gone.extend(target.photo);
                }
            }
        }
        report.photos = gone.len();
        let mut index = index.write().expect("index lock");
        for id in gone {
            index.set_edit_file(id, EditFileState::None, None, 0, &[]);
        }
        report
    }
}

/// Adds the edit files in `folder` whose photo isn't beside them, and
/// returns the folders in it. A folder that can't be listed has neither.
/// What the scan passes over is passed over here: hidden files, such as the
/// `._` files macOS leaves on other systems' drives, and links.
fn orphans_in(folder: &Path, orphans: &mut Vec<(PathBuf, u64)>) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return folders;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let (Some(name), Ok(metadata)) = (name.to_str(), entry.metadata()) else {
            continue;
        };
        if metadata.file_type().is_symlink() || is_skipped(name, &metadata) {
            continue;
        }
        if metadata.is_dir() {
            folders.push(entry.path());
            continue;
        }
        let Some(photo) = photo_name(name) else {
            continue;
        };
        // Any file of that name, photo or not, means it isn't an orphan, and
        // so does not being able to tell.
        let gone = matches!(
            fs::symlink_metadata(folder.join(photo)),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
        if metadata.is_file() && gone {
            orphans.push((entry.path(), metadata.len()));
        }
    }
    folders
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Library {
        dir: tempfile::TempDir,
        trash: tempfile::TempDir,
        index: RwLock<Index>,
    }

    fn jpeg(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
        bytes.extend([7; 512]);
        fs::write(path, bytes).unwrap();
    }

    /// A real edit file giving the photo a rating.
    fn rating(path: &Path, stars: u8) {
        let identity = seura_edit::PhotoIdentity {
            file: path.file_name().unwrap().to_string_lossy().into_owned(),
            size: fs::metadata(path).unwrap().len(),
            sha256: None,
            width: None,
            height: None,
        };
        let mut file = seura_edit::EditFile::create(
            &edit_file_path(path),
            seura_edit::EditDocument::new_for_photo(&identity),
        );
        let now = time::OffsetDateTime::now_utc();
        file.document
            .apply(
                &seura_edit::Action {
                    label: "Rating".into(),
                    edits: vec![seura_edit::Edit::Rating(stars)],
                },
                now,
            )
            .unwrap();
        let writer = seura_edit::Writer {
            app: "Seura Photos",
            version: "0.0.0-test",
        };
        file.save(writer, now).unwrap();
    }

    /// `A/one.jpg` rated, `A/two.jpg` without an edit file, `A/B/three.jpg`
    /// rated, an orphan in `A`, and a file of the user's named nearly like
    /// an edit file.
    fn library() -> Library {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("A");
        for name in ["one.jpg", "two.jpg", "B/three.jpg"] {
            jpeg(&a.join(name));
        }
        rating(&a.join("one.jpg"), 3);
        rating(&a.join("B/three.jpg"), 5);
        fs::write(a.join("gone.jpg.seura.json"), b"{}").unwrap();
        fs::write(a.join("notes.seura.json.txt"), b"mine").unwrap();
        let mut index = Index::new();
        index.add_root(&a).unwrap();
        let root = index.roots()[0].clone();
        index.scan(&root);
        Library {
            dir,
            trash: tempfile::tempdir().unwrap(),
            index: RwLock::new(index),
        }
    }

    impl Library {
        fn a(&self) -> PathBuf {
            self.index.read().unwrap().roots()[0].clone()
        }

        fn preview(&self, scope: &CleanupScope) -> CleanupPreview {
            Index::cleanup_preview(&self.index, scope)
        }

        fn clean_up(&self, scope: &CleanupScope, has_trash: bool) -> (CleanupReport, Vec<String>) {
            let sent = RefCell::new(Vec::new());
            let report = Index::clean_up_with(&self.index, scope, &|_| has_trash, &|paths| {
                for path in paths {
                    sent.borrow_mut()
                        .push(path.file_name().unwrap().to_string_lossy().into_owned());
                    fs::rename(path, self.trash.path().join(path.file_name().unwrap()))?;
                }
                Ok(())
            });
            let mut sent = sent.into_inner();
            sent.sort();
            (report, sent)
        }
    }

    #[test]
    fn a_folder_with_photos_only_in_its_subfolders_covers_them() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("2024/June/one.jpg");
        jpeg(&photo);
        rating(&photo, 3);
        let mut index = Index::new();
        index.add_root(dir.path()).unwrap();
        let root = index.roots()[0].clone();
        index.scan(&root);
        let index = RwLock::new(index);
        let preview = |subfolders| {
            let folder = root.clone();
            Index::cleanup_preview(&index, &CleanupScope::Folder { folder, subfolders }).edit_files
        };
        assert_eq!(preview(true), 1);
        assert_eq!(preview(false), 0);
    }

    #[test]
    fn a_folder_without_its_subfolders_loses_only_its_own_edit_files() {
        let library = library();
        let scope = CleanupScope::Folder {
            folder: library.a(),
            subfolders: false,
        };
        let preview = library.preview(&scope);
        assert_eq!((preview.edit_files, preview.orphans), (2, 1));
        assert_eq!(preview.photos_losing, 1);
        assert!(preview.edited.is_empty());

        let (report, sent) = library.clean_up(&scope, true);
        assert_eq!((report.removed, report.photos), (2, 1));
        assert!(report.left.is_empty(), "{report:?}");
        assert_eq!(sent, ["gone.jpg.seura.json", "one.jpg.seura.json"]);
        // The subfolder's edit file and the user's file stay.
        let a = library.a();
        assert!(a.join("B/three.jpg.seura.json").is_file());
        assert!(a.join("notes.seura.json.txt").is_file());
        // The index forgets the rating.
        let index = library.index.read().unwrap();
        let one = index
            .photo_ids()
            .find(|id| index.path(*id).unwrap().ends_with("one.jpg"))
            .unwrap();
        assert_eq!(index.photo(one).unwrap().rating, 0);
        assert_eq!(index.photo(one).unwrap().edit_file, EditFileState::None);
    }

    #[test]
    fn with_subfolders_and_for_the_library_every_edit_file_goes_orphans_too() {
        for scope in [
            CleanupScope::Folder {
                folder: library().a(),
                subfolders: true,
            },
            CleanupScope::Library,
        ] {
            let library = library();
            let scope = match scope {
                CleanupScope::Folder { subfolders, .. } => CleanupScope::Folder {
                    folder: library.a(),
                    subfolders,
                },
                other => other,
            };
            // Left when the photos were moved elsewhere: the index has no
            // folder there.
            let moved = library.a().join("Moved/2023");
            fs::create_dir_all(&moved).unwrap();
            fs::write(moved.join("away.jpg.seura.json"), b"{}").unwrap();
            let preview = library.preview(&scope);
            assert_eq!(preview.photos_losing, 2);
            assert_eq!((preview.edit_files, preview.orphans), (4, 2));
            let (report, sent) = library.clean_up(&scope, true);
            assert_eq!((report.removed, report.photos), (4, 2));
            assert_eq!(
                sent,
                [
                    "away.jpg.seura.json",
                    "gone.jpg.seura.json",
                    "one.jpg.seura.json",
                    "three.jpg.seura.json"
                ]
            );
            assert!(library.a().join("notes.seura.json.txt").is_file());
        }
    }

    #[test]
    fn orphans_are_only_edit_files_whose_photo_is_gone() {
        let library = library();
        // An edit file beside a file that isn't a photo isn't an orphan.
        fs::write(library.a().join("readme.txt"), b"").unwrap();
        fs::write(library.a().join("readme.txt.seura.json"), b"{}").unwrap();
        let preview = library.preview(&CleanupScope::Orphans);
        assert_eq!((preview.edit_files, preview.orphans), (1, 1));
        assert_eq!(preview.size, 2);
        assert_eq!(preview.photos_losing, 0);

        let (report, sent) = library.clean_up(&CleanupScope::Orphans, true);
        assert_eq!((report.removed, report.photos), (1, 0));
        assert_eq!(sent, ["gone.jpg.seura.json"]);
        assert!(library.a().join("one.jpg.seura.json").is_file());
        assert!(library.a().join("readme.txt.seura.json").is_file());
    }

    #[test]
    fn orphans_are_found_in_folders_with_no_photos_left() {
        let library = library();
        let a = library.a();
        for folder in ["Moved/2023", ".hidden"] {
            fs::create_dir_all(a.join(folder)).unwrap();
            fs::write(a.join(folder).join("away.jpg.seura.json"), b"{}").unwrap();
        }
        // What macOS leaves beside files on other systems' drives.
        fs::write(a.join("Moved/._away.jpg.seura.json"), b"mac").unwrap();
        // Scanning again drops the folders with no photos, as at launch.
        library.index.write().unwrap().scan(&a);
        assert!(
            library
                .index
                .read()
                .unwrap()
                .folder_id(&a.join("Moved"))
                .is_none()
        );
        assert_eq!(library.preview(&CleanupScope::Orphans).orphans, 2);
        let (report, sent) = library.clean_up(&CleanupScope::Orphans, true);
        assert_eq!(report.removed, 2);
        assert_eq!(sent, ["away.jpg.seura.json", "gone.jpg.seura.json"]);
        assert!(!a.join("Moved/2023/away.jpg.seura.json").exists());
        assert!(a.join(".hidden/away.jpg.seura.json").is_file());
        assert!(a.join("Moved/._away.jpg.seura.json").is_file());
    }

    #[test]
    fn a_drive_that_isn_t_connected_is_counted_and_left_cln_3_cln_4() {
        let library = library();
        let a = library.a();
        fs::rename(&a, library.dir.path().join("elsewhere")).unwrap();
        let folder = CleanupScope::Folder {
            folder: a.clone(),
            subfolders: true,
        };
        for scope in [&CleanupScope::Library, &folder] {
            let preview = library.preview(scope);
            assert_eq!((preview.edit_files, preview.size), (0, 0));
            assert_eq!(preview.photos_losing, 0);
            assert_eq!(preview.not_connected, 2);
            let (report, sent) = library.clean_up(scope, true);
            assert_eq!(report.removed, 0);
            assert!(sent.is_empty());
            assert_eq!(report.left.len(), 2);
            assert!(
                report
                    .left
                    .iter()
                    .all(|(_, problem)| *problem == CleanupProblem::NotConnected)
            );
        }
        // The library still has the ratings, for when it's connected again.
        let index = library.index.read().unwrap();
        assert!(
            index
                .photo_ids()
                .any(|id| index.photo(id).unwrap().rating == 3)
        );
    }

    #[test]
    fn a_drive_that_goes_during_clean_up_isn_t_counted_as_removed() {
        let library = library();
        let a = library.a();
        let away = library.dir.path().join("elsewhere");
        let report =
            Index::clean_up_with(&library.index, &CleanupScope::Library, &|_| true, &|_| {
                fs::rename(&a, &away)
            });
        assert_eq!(report.removed, 0);
        assert_eq!(report.left.len(), 3);
        assert!(
            report
                .left
                .iter()
                .all(|(_, problem)| *problem == CleanupProblem::NotConnected)
        );
    }

    #[test]
    fn on_a_drive_with_no_trash_everything_is_left_and_counted() {
        let library = library();
        let (report, sent) = library.clean_up(&CleanupScope::Library, false);
        assert_eq!(report.removed, 0);
        assert!(sent.is_empty());
        assert_eq!(report.left.len(), 3);
        assert!(
            report
                .left
                .iter()
                .all(|(_, problem)| *problem == CleanupProblem::NoTrash)
        );
        assert!(library.a().join("one.jpg.seura.json").is_file());
    }

    #[test]
    fn read_only_folders_are_left_and_counted() {
        let library = library();
        let a = library.a();
        {
            let mut index = library.index.write().unwrap();
            let a = index.folder_id(&a).unwrap();
            index.set_read_only(a, true);
        }
        let (report, sent) = library.clean_up(&CleanupScope::Library, true);
        assert_eq!(sent, ["three.jpg.seura.json"]);
        assert_eq!(
            report.left,
            ["one.jpg.seura.json", "gone.jpg.seura.json"]
                .map(|name| (library.a().join(name), CleanupProblem::ReadOnly))
        );
    }

    #[test]
    fn a_folder_outside_the_library_covers_nothing() {
        let library = library();
        let scope = CleanupScope::Folder {
            folder: library.dir.path().to_path_buf(),
            subfolders: true,
        };
        let (report, sent) = library.clean_up(&scope, true);
        assert_eq!(report, CleanupReport::default());
        assert!(sent.is_empty());
    }

    #[test]
    fn what_the_trash_refuses_is_reported_and_stays() {
        let library = library();
        let report =
            Index::clean_up_with(&library.index, &CleanupScope::Library, &|_| true, &|_| {
                Err(io::Error::other("in use"))
            });
        assert_eq!(report.removed, 0);
        assert_eq!(report.left.len(), 3);
        assert!(
            report
                .left
                .iter()
                .all(|(_, problem)| *problem == CleanupProblem::Failed("in use".into()))
        );
    }
}
