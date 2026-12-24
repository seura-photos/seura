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
//! 2026-12-04).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use seura_edit::edit_file_path;

use crate::index::{EditFileState, Filter, FolderId, Index, PhotoId, Scope};
use crate::platform::{has_trash, is_placeholder, trash_refused};

/// What every edit file's name ends with (edit format, "Files").
const EDIT_FILE_SUFFIX: &str = ".seura.json";

/// Which edit files Clean up looks at (CLN-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanupScope {
    /// The edit files of a library folder's photos, and of its subfolders'
    /// photos if asked.
    Folder { folder: PathBuf, subfolders: bool },
    /// The edit files of every photo in the library.
    Library,
    /// Edit files anywhere in the library whose photo is gone: no file of
    /// the name they're for is beside them.
    Orphans,
}

/// An edit file Clean up would remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupTarget {
    pub path: PathBuf,
    /// The photo it belongs to; `None` for an orphan.
    pub photo: Option<PhotoId>,
    pub folder: FolderId,
    pub size: u64,
}

/// What Clean up would remove, for the preview (CLN-3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPreview {
    pub edit_files: usize,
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
    /// It couldn't be downloaded, or the system didn't move it, with its
    /// reason when it gave one.
    Failed(String),
}

/// What Clean up did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Edit files moved to the Recycle Bin or Trash.
    pub removed: usize,
    /// Edit files left where they were, and why.
    pub left: Vec<(PathBuf, CleanupProblem)>,
}

/// Whether `name` is an edit file's name, and if so, the photo's name.
fn photo_name(name: &str) -> Option<&str> {
    name.strip_suffix(EDIT_FILE_SUFFIX)
        .filter(|photo| !photo.is_empty())
}

impl Index {
    /// The library folders a scope covers. A folder that isn't in the
    /// library covers nothing.
    fn cleanup_folders(&self, scope: &CleanupScope) -> Vec<FolderId> {
        match scope {
            CleanupScope::Folder { folder, subfolders } => {
                // A folder whose photos are all in its subfolders isn't in
                // the index itself, so folders are matched by path.
                let covered = |chosen: &Path| -> Vec<FolderId> {
                    // Never one above the library's folders, or beside them.
                    if !self.roots().iter().any(|root| chosen.starts_with(root)) {
                        return Vec::new();
                    }
                    self.folders()
                        .filter(|(_, folder)| {
                            folder.path == *chosen
                                || (*subfolders && folder.path.starts_with(chosen))
                        })
                        .map(|(id, _)| id)
                        .collect()
                };
                // As the index spells it, or another way to the same folder,
                // such as macOS's /var for /private/var.
                let found = covered(folder);
                if !found.is_empty() {
                    return found;
                }
                crate::index::normalize(folder)
                    .map_or_else(|_| Vec::new(), |folder| covered(&folder))
            }
            CleanupScope::Library | CleanupScope::Orphans => {
                self.folders().map(|(id, _)| id).collect()
            }
        }
    }

    /// What Clean up would remove, from the index alone, so it's quick enough
    /// to follow every change of choice. Orphans aren't in the index, so for
    /// that scope this lists their folders on disk.
    pub fn cleanup_preview(&self, scope: &CleanupScope) -> CleanupPreview {
        let mut preview = CleanupPreview::default();
        if *scope == CleanupScope::Orphans {
            for target in self.cleanup_targets(scope) {
                preview.edit_files += 1;
                preview.size += target.size;
            }
            return preview;
        }
        for folder in self.cleanup_folders(scope) {
            for id in self.query(Scope::Folder(folder), &Filter::default()) {
                let Some(photo) = self.photo(id) else {
                    continue;
                };
                if photo.edit_file == EditFileState::None {
                    continue;
                }
                preview.edit_files += 1;
                preview.size += photo.edit_file_stamp.map_or(0, |(size, _)| size);
                let edited = photo.edit_file == EditFileState::Read { edited: true };
                if edited
                    || photo.edit_file == EditFileState::Unreadable
                    || photo.rating > 0
                    || !photo.tags.is_empty()
                {
                    preview.photos_losing += 1;
                }
                if edited {
                    preview.edited.push(id);
                }
            }
        }
        preview
    }

    /// The edit files a scope covers, as they are on disk now: a photo's
    /// edit file is listed if it's there, whatever the index last read.
    /// Only regular files named like an edit file are ever listed.
    pub fn cleanup_targets(&self, scope: &CleanupScope) -> Vec<CleanupTarget> {
        let mut targets = Vec::new();
        for folder in self.cleanup_folders(scope) {
            let Some(path) = self.folder(folder).map(|folder| folder.path.clone()) else {
                continue;
            };
            if *scope == CleanupScope::Orphans {
                targets.extend(orphans_in(&path, folder));
                continue;
            }
            for id in self.query(Scope::Folder(folder), &Filter::default()) {
                let Some(photo) = self.path(id) else {
                    continue;
                };
                let edit_file = edit_file_path(&photo);
                if let Ok(metadata) = fs::symlink_metadata(&edit_file)
                    && metadata.is_file()
                {
                    targets.push(CleanupTarget {
                        path: edit_file,
                        photo: Some(id),
                        folder,
                        size: metadata.len(),
                    });
                }
            }
        }
        targets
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
        let (targets, read_only) = {
            let index = index.read().expect("index lock");
            let targets = index.cleanup_targets(scope);
            let read_only: HashMap<FolderId, bool> = targets
                .iter()
                .map(|target| {
                    let read_only = index
                        .folder(target.folder)
                        .is_some_and(|folder| folder.read_only);
                    (target.folder, read_only)
                })
                .collect();
            (targets, read_only)
        };

        let mut chosen = Vec::new();
        // Asked once per folder.
        let mut trash_for: HashMap<FolderId, bool> = HashMap::new();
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
            if read_only.get(&target.folder).copied().unwrap_or(false) {
                report.left.push((target.path, CleanupProblem::ReadOnly));
                continue;
            }
            let folder = target.path.parent().unwrap_or(&target.path).to_path_buf();
            if !*trash_for
                .entry(target.folder)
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
                // Gone already, or no longer a file: nothing to do.
                _ => {}
            }
        }
        if chosen.is_empty() {
            return report;
        }

        let paths: Vec<PathBuf> = chosen.iter().map(|target| target.path.clone()).collect();
        let result = trash_all(&paths);

        let mut index = index.write().expect("index lock");
        for target in chosen {
            if fs::symlink_metadata(&target.path).is_ok() {
                // The system's words, when it said why; empty when it
                // reported success but left the file where it was.
                let reason = match &result {
                    Err(error) => error.to_string(),
                    Ok(()) => String::new(),
                };
                report
                    .left
                    .push((target.path, CleanupProblem::Failed(reason)));
                continue;
            }
            report.removed += 1;
            if let Some(id) = target.photo {
                index.set_edit_file(id, EditFileState::None, None, 0, &[]);
            }
        }
        report
    }
}

/// The edit files in `folder` whose photo isn't beside them. A folder that
/// can't be listed has none.
fn orphans_in(folder: &Path, id: FolderId) -> Vec<CleanupTarget> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut orphans = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(photo) = name.to_str().and_then(photo_name) else {
            continue;
        };
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() || entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
            continue;
        }
        // Any file of that name, photo or not, means it isn't an orphan.
        if fs::symlink_metadata(folder.join(photo)).is_ok() {
            continue;
        }
        orphans.push(CleanupTarget {
            path: entry.path(),
            photo: None,
            folder: id,
            size: metadata.len(),
        });
    }
    orphans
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
        let preview = |subfolders| {
            index
                .cleanup_preview(&CleanupScope::Folder {
                    folder: root.clone(),
                    subfolders,
                })
                .edit_files
        };
        assert_eq!(preview(true), 1);
        assert_eq!(preview(false), 0);
    }

    #[test]
    fn a_folder_without_its_subfolders_loses_only_its_own_photos_edit_files() {
        let library = library();
        let scope = CleanupScope::Folder {
            folder: library.a(),
            subfolders: false,
        };
        let preview = library.index.read().unwrap().cleanup_preview(&scope);
        assert_eq!(preview.edit_files, 1);
        assert_eq!(preview.photos_losing, 1);
        assert!(preview.edited.is_empty());

        let (report, sent) = library.clean_up(&scope, true);
        assert_eq!(report.removed, 1);
        assert!(report.left.is_empty(), "{report:?}");
        assert_eq!(sent, ["one.jpg.seura.json"]);
        // The orphan, the subfolder's edit file and the user's file stay.
        let a = library.a();
        assert!(a.join("gone.jpg.seura.json").is_file());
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
    fn with_subfolders_and_for_the_library_every_photo_s_edit_file_goes() {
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
            assert_eq!(
                library
                    .index
                    .read()
                    .unwrap()
                    .cleanup_preview(&scope)
                    .photos_losing,
                2
            );
            let (report, sent) = library.clean_up(&scope, true);
            assert_eq!(report.removed, 2);
            assert_eq!(sent, ["one.jpg.seura.json", "three.jpg.seura.json"]);
            // Never the orphan: it isn't a photo's.
            assert!(library.a().join("gone.jpg.seura.json").is_file());
        }
    }

    #[test]
    fn orphans_are_only_edit_files_whose_photo_is_gone() {
        let library = library();
        // An edit file beside a file that isn't a photo isn't an orphan.
        fs::write(library.a().join("readme.txt"), b"").unwrap();
        fs::write(library.a().join("readme.txt.seura.json"), b"{}").unwrap();
        let preview = library
            .index
            .read()
            .unwrap()
            .cleanup_preview(&CleanupScope::Orphans);
        assert_eq!(preview.edit_files, 1);
        assert_eq!(preview.size, 2);
        assert_eq!(preview.photos_losing, 0);

        let (report, sent) = library.clean_up(&CleanupScope::Orphans, true);
        assert_eq!(report.removed, 1);
        assert_eq!(sent, ["gone.jpg.seura.json"]);
        assert!(library.a().join("one.jpg.seura.json").is_file());
        assert!(library.a().join("readme.txt.seura.json").is_file());
    }

    #[test]
    fn on_a_drive_with_no_trash_everything_is_left_and_counted() {
        let library = library();
        let (report, sent) = library.clean_up(&CleanupScope::Library, false);
        assert_eq!(report.removed, 0);
        assert!(sent.is_empty());
        assert_eq!(report.left.len(), 2);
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
            [(
                library.a().join("one.jpg.seura.json"),
                CleanupProblem::ReadOnly
            )]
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
        assert_eq!(report.left.len(), 2);
        assert!(
            report
                .left
                .iter()
                .all(|(_, problem)| *problem == CleanupProblem::Failed("in use".into()))
        );
    }
}
