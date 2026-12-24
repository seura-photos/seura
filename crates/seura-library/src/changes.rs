//! Changing photos' tags and ratings from the Library (M3 slice 1), and
//! their edits from the Editor (M4 slice 1): the one path every view uses to
//! write edit files, so the rules live in one place (FIL-1, FIL-2, TAG-7;
//! CLAUDE.md rules 1 to 5).
//!
//! Each photo's edit file is read, changed, and saved atomically, or moved to
//! the Trash when nothing is left in it, and the index is updated with what
//! was written. Files are written without holding the index's lock, which is
//! taken for each photo's lookup and record, so browsing goes on meanwhile.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use seura_edit::{
    Action, Edit, EditDocument, EditFile, PhotoIdentity, SaveError, Step, Writer, edit_file_path,
};
use time::OffsetDateTime;

use crate::fingerprint::{fingerprint_file, to_hex};
use crate::index::{EditFileState, FileTime, Index, PhotoId};
use crate::platform::{can_add_files, is_read_only_error};

/// One change, made to every photo in a selection: one action (BRW-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// 0 to 5 stars; 0 clears the rating (TAG-6).
    Rating(u8),
    /// Adds the tag where it's missing (TAG-3).
    AddTag(String),
    /// Removes the tag where it's present (TAG-4).
    RemoveTag(String),
    /// Turns each photo a quarter clockwise or counterclockwise, as its own
    /// edits show it (BRW-10, EDT-4). Each photo's action depends on its
    /// edits, so the app makes it: see [`Index::change_recorded_with`].
    Rotate { clockwise: bool },
    /// One-click enhance for each photo (BRW-10, EDT-12), from its own
    /// pixels, which the app reads: see [`Index::change_recorded_with`].
    Enhance,
    /// The copied edits, onto each photo (PRE-1, PRE-2). Each photo's action
    /// depends on its edits and shape: see [`Index::change_recorded_with`].
    Paste,
    /// The preset with this name, onto each photo (PRE-4), made as a paste
    /// is: see [`Index::change_recorded_with`].
    Preset(String),
    /// Takes the marks for deletion off photos (REV-6). Marks aren't in edit
    /// files: see [`crate::Action::unmarked`].
    Unmark,
}

impl Change {
    /// The label recorded in each edit file's history.
    pub fn label(&self) -> &'static str {
        match self {
            Change::Rating(_) => "Rating",
            Change::AddTag(_) => "Add tag",
            Change::RemoveTag(_) => "Remove tag",
            Change::Rotate { clockwise: true } => "Rotate right",
            Change::Rotate { clockwise: false } => "Rotate left",
            Change::Enhance => "Enhance",
            Change::Paste => seura_edit::PASTE,
            Change::Preset(_) => seura_edit::APPLY_PRESET,
            Change::Unmark => "Unmark",
        }
    }
}

/// Why a photo couldn't be changed. Its edit file is as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The folder is read-only (TAG-7).
    ReadOnly,
    /// The edit file exists but can't be read, so it's never overwritten
    /// (FIL-4; CLAUDE.md rule 4).
    Unreadable,
    /// The edit file changed on disk while this change was being made
    /// (FIL-3); the watcher reads it again.
    ChangedOnDisk,
    /// The photo is no longer in the library.
    Gone,
    /// The photo is only in the cloud, and the change needs its pixels,
    /// which reading would download (LIB-9).
    CloudOnly,
    /// Anything else, such as a full drive.
    Failed(String),
}

/// What a change did, photo by photo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeReport {
    /// Photos whose edit file was written, created, or moved to the Trash.
    pub changed: Vec<PhotoId>,
    /// Photos the change couldn't be made to.
    pub problems: Vec<(PhotoId, Problem)>,
}

/// A photo's fingerprint, with the size and modification time it's valid for.
type Fingerprint = ([u8; 32], u64, FileTime);

/// What's needed to change one photo, copied from the index.
struct Target {
    path: PathBuf,
    placeholder: bool,
    read_only: bool,
    /// The index's fingerprint, if it has one.
    fingerprint: Option<Fingerprint>,
    dimensions: Option<(u32, u32)>,
}

/// What was written for one photo.
pub(crate) struct Written {
    state: EditFileState,
    stamp: Option<(u64, FileTime)>,
    rating: u8,
    tags: Vec<String>,
    /// The fingerprint computed for a new edit file, to cache.
    fingerprint: Option<Fingerprint>,
    /// The record the change wrote, for undo to find again (BRW-11).
    pub(crate) record: Option<serde_json::Value>,
    /// The document, when the file went to the Trash with nothing left in
    /// it, for undo to bring back (BRW-11; Nevada, 2026-10-26).
    pub(crate) removed: Option<EditDocument>,
}

impl Index {
    /// Makes `change` to each photo in `ids`, writing their edit files.
    /// `trash` moves a file to the Recycle Bin or Trash: [`crate::move_to_trash`],
    /// or a stand-in in tests. One change at a time: the caller sees to that,
    /// so two never interleave on a photo.
    pub fn change_shared(
        index: &RwLock<Index>,
        ids: &[PhotoId],
        change: &Change,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> ChangeReport {
        Index::change_recorded(index, ids, change, writer, at, trash).0
    }

    /// [`Index::change_shared`], also returning the action as undo needs
    /// it: what each photo's history recorded (BRW-11).
    pub fn change_recorded(
        index: &RwLock<Index>,
        ids: &[PhotoId],
        change: &Change,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> (ChangeReport, crate::undo::Action) {
        Index::change_recorded_with(index, ids, change, None, writer, at, trash)
    }

    /// As [`Index::change_recorded`], with each photo's action made by
    /// `make` when given: from the photo's path, whether it's only in the
    /// cloud, its upright size if known, and its edit file as loaded. Rotate,
    /// Enhance, Paste and Preset need it, since what they do depends on each
    /// photo's edits, pixels and shape.
    pub fn change_recorded_with(
        index: &RwLock<Index>,
        ids: &[PhotoId],
        change: &Change,
        make: Option<MakeAction<'_>>,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> (ChangeReport, crate::undo::Action) {
        let mut report = ChangeReport::default();
        let mut action = crate::undo::Action::new(change.clone());
        // A typed tag takes the form the library already has, whatever its
        // case (TAG-2), so `Family` adds `family`.
        let resolved;
        let change = match change {
            Change::AddTag(tag) => {
                let Some(tag) = seura_edit::clean_tags(std::slice::from_ref(tag)).pop() else {
                    return (report, action);
                };
                let existing = index
                    .read()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .matching_tag(&tag)
                    .map(String::from);
                resolved = Change::AddTag(existing.unwrap_or(tag));
                &resolved
            }
            other => other,
        };
        for &id in ids {
            let target = index
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .target(id);
            let Some(target) = target else {
                report.problems.push((id, Problem::Gone));
                continue;
            };
            if target.read_only {
                report.problems.push((id, Problem::ReadOnly));
                continue;
            }
            let path = target.path.clone();
            let placeholder = target.placeholder;
            let dimensions = target.dimensions;
            match write(
                &target,
                None,
                |loaded| match make {
                    Some(make) => make(&path, placeholder, dimensions, loaded),
                    None => Ok(action_for(change, loaded)),
                },
                writer,
                at,
                trash,
            ) {
                Ok(None) => {}
                Ok(Some(mut written)) => {
                    action.touched(id, &target.path, &mut written);
                    index
                        .write()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .record_written(id, &target.path, written);
                    report.changed.push(id);
                }
                Err(problem) => {
                    if problem == Problem::ReadOnly {
                        index
                            .write()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .mark_read_only(id);
                    }
                    report.problems.push((id, problem));
                }
            }
        }
        (report, action)
    }

    /// Asks a photo's file whether it's still only in the cloud, which only
    /// reads its attributes, and records the answer: reading a cloud-only
    /// photo downloads it (LIB-9). Returns whether that changed anything.
    pub fn refresh_placeholder(index: &RwLock<Index>, id: PhotoId) -> bool {
        let path = index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .path(id);
        let Some(placeholder) = path.and_then(|path| {
            let metadata = std::fs::metadata(&path).ok()?;
            Some(crate::platform::is_cloud_only(&path, &metadata))
        }) else {
            return false;
        };
        let mut index = index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match index.photo_mut(id) {
            Some(photo) if photo.placeholder != placeholder => {
                photo.placeholder = placeholder;
                true
            }
            _ => false,
        }
    }

    /// Changes one photo's edits from the Editor (EDT-11), as `action`,
    /// writing its edit file through the same path as the Library's changes.
    /// Not recorded for the Library's undo: the photo's own history has it
    /// (EDT-9). `Ok(false)` if the action changes nothing.
    pub fn edit_photo(
        index: &RwLock<Index>,
        id: PhotoId,
        action: &Action,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> Result<bool, Problem> {
        let mut kept = None;
        Index::edit_photo_with(index, id, &mut kept, |_| action.clone(), writer, at, trash)
    }

    /// The same, with the action made from the edit file as loaded (none
    /// if the photo has none yet), for a change that depends on what's
    /// there, such as revert (EDT-10).
    ///
    /// `kept` is the Editor's, as for [`Index::step_photo`]: the document
    /// of an edit file that went to the Trash because nothing was left in
    /// it. Without a file on disk, the change starts from it, so the
    /// photo's history goes on and the change before can still be undone.
    /// It's updated with what's on disk now.
    pub fn edit_photo_with(
        index: &RwLock<Index>,
        id: PhotoId,
        kept: &mut Option<EditDocument>,
        make: impl FnOnce(Option<&EditFile>) -> Action,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> Result<bool, Problem> {
        let target = index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .target(id)
            .ok_or(Problem::Gone)?;
        if target.read_only {
            return Err(Problem::ReadOnly);
        }
        match write(
            &target,
            kept.clone(),
            |loaded| Ok(make(loaded)),
            writer,
            at,
            trash,
        ) {
            Ok(None) => Ok(false),
            Ok(Some(mut written)) => {
                *kept = written.removed.take();
                index
                    .write()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .record_written(id, &target.path, written);
                Ok(true)
            }
            Err(problem) => {
                if problem == Problem::ReadOnly {
                    index
                        .write()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .mark_read_only(id);
                }
                Err(problem)
            }
        }
    }

    /// Undoes or redoes the last change in one photo's own history, from the
    /// Editor (EDT-9): whatever made it, the Editor or the Library, since
    /// they share each photo's history. The edit format's consistency check
    /// comes first; a record that fails it is discarded, and that's saved.
    ///
    /// `kept` is the document of an edit file that went to the Trash
    /// because undo left nothing in it, so redo can write it back, as the
    /// Library's undo does (BRW-11). It's updated with what's on disk now.
    pub fn step_photo(
        index: &RwLock<Index>,
        id: PhotoId,
        undo: bool,
        kept: &mut Option<EditDocument>,
        writer: Writer,
        at: OffsetDateTime,
        trash: &dyn Fn(&Path) -> io::Result<()>,
    ) -> Result<Step, Problem> {
        let target = index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .target(id)
            .ok_or(Problem::Gone)?;
        if target.read_only {
            return Err(Problem::ReadOnly);
        }
        let edit_path = edit_file_path(&target.path);
        let folder = target.path.parent().unwrap_or(Path::new(""));
        let loaded = EditFile::load(&edit_path).map_err(|error| match error {
            seura_edit::LoadError::Read(_) => Problem::Unreadable,
            seura_edit::LoadError::Io(error) => io_problem(&error, folder),
        })?;
        let mut file = match (loaded, kept.as_ref()) {
            // A file on disk is the photo's history now, whatever was kept.
            (Some(file), _) => file,
            // Saving checks again, at the last moment, that nothing has
            // appeared there since.
            (None, Some(document)) => EditFile::create(&edit_path, document.clone()),
            (None, None) => return Ok(Step::Nothing),
        };
        let step = if undo {
            file.document.undo()
        } else {
            file.document.redo()
        }
        .map_err(|error| Problem::Failed(error.to_string()))?;
        if step == Step::Nothing {
            return Ok(step);
        }
        let mut written = finish(file, folder, writer, at, trash)?;
        *kept = written.removed.take();
        index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .record_written(id, &target.path, written);
        Ok(step)
    }

    fn target(&self, id: PhotoId) -> Option<Target> {
        let photo = self.photo(id)?;
        let folder = self.folder(photo.folder)?;
        Some(Target {
            path: folder.path.join(&*photo.name),
            placeholder: photo.placeholder,
            read_only: folder.read_only,
            fingerprint: photo
                .fingerprint
                .map(|fingerprint| (fingerprint, photo.size, photo.modified)),
            dimensions: photo.dimensions,
        })
    }

    /// Records what was written for a photo, unless the photo changed or
    /// moved meanwhile, in which case a scan catches up. Its new stamp means
    /// the watcher's report of this write finds nothing to read again.
    pub(crate) fn record_written(&mut self, id: PhotoId, path: &Path, written: Written) {
        if self.path(id).as_deref() != Some(path) {
            return;
        }
        if let Some((fingerprint, size, modified)) = written.fingerprint
            && let Some(photo) = self.photo_mut(id)
            && (photo.size, photo.modified) == (size, modified)
        {
            photo.fingerprint = Some(fingerprint);
        }
        self.set_edit_file(
            id,
            written.state,
            written.stamp,
            written.rating,
            &written.tags,
        );
    }

    fn mark_read_only(&mut self, id: PhotoId) {
        if let Some(folder) = self.photo(id).map(|photo| photo.folder) {
            self.set_read_only(folder, true);
        }
    }
}

/// Revert's label in the history.
pub const REVERT: &str = "Revert to original";

/// Revert to original (EDT-10): removes each of Seura's operations that's
/// on, as one action. Kept: tags and rating; other apps' operations and
/// versions Seura can't edit, which undo couldn't bring back whole (a
/// history record has only their `params`; CLAUDE.md rule 4); and
/// operations that are off, which aren't drawn, and which undo would bring
/// back on.
pub fn revert_action(document: Option<&EditDocument>) -> Action {
    Action {
        label: REVERT.into(),
        edits: document
            .map(EditDocument::operations)
            .unwrap_or_default()
            .into_iter()
            .filter(|operation| operation.enabled)
            .filter_map(|operation| operation.core)
            .map(|core| Edit::Remove(core.id()))
            .collect(),
    }
}

/// A Library change as an action on a photo's edit file, as `loaded` (none
/// if the photo has no edit file yet).
fn action_for(change: &Change, loaded: Option<&EditFile>) -> Action {
    let current_tags = loaded.map(|file| file.document.tags()).unwrap_or_default();
    let edit = match change {
        Change::Rating(stars) => Edit::Rating((*stars).min(5)),
        Change::AddTag(tag) => {
            let mut tags = current_tags;
            tags.push(tag.clone());
            Edit::Tags(tags)
        }
        Change::RemoveTag(tag) => {
            let key = seura_edit::tag_key(tag);
            Edit::Tags(
                current_tags
                    .into_iter()
                    .filter(|t| seura_edit::tag_key(t) != key)
                    .collect(),
            )
        }
        // Made by the app for each photo (`change_recorded_with`); without
        // it, nothing changes.
        Change::Rotate { .. }
        | Change::Enhance
        | Change::Paste
        | Change::Preset(_)
        | Change::Unmark => {
            return Action {
                label: change.label().into(),
                edits: Vec::new(),
            };
        }
    };
    Action {
        label: change.label().into(),
        edits: vec![edit],
    }
}

/// Makes one photo's action for [`Index::change_recorded_with`]: from its
/// path, whether it's only in the cloud, its upright size if known, and its
/// edit file as loaded.
pub type MakeAction<'a> =
    &'a dyn Fn(&Path, bool, Option<(u32, u32)>, Option<&EditFile>) -> Result<Action, Problem>;

/// Changes one photo's edit file with the action `make` gives for the file
/// as it's loaded now. `None` if the action changes nothing.
fn write(
    target: &Target,
    base: Option<EditDocument>,
    make: impl FnOnce(Option<&EditFile>) -> Result<Action, Problem>,
    writer: Writer,
    at: OffsetDateTime,
    trash: &dyn Fn(&Path) -> io::Result<()>,
) -> Result<Option<Written>, Problem> {
    let edit_path = edit_file_path(&target.path);
    let folder = target.path.parent().unwrap_or(Path::new(""));
    let loaded = EditFile::load(&edit_path).map_err(|error| match error {
        seura_edit::LoadError::Read(_) => Problem::Unreadable,
        seura_edit::LoadError::Io(error) => io_problem(&error, folder),
    })?;
    // Without a file, `base` is where the change starts, if given; saving
    // checks again, at the last moment, that nothing has appeared since.
    let loaded = loaded.or_else(|| base.map(|document| EditFile::create(&edit_path, document)));
    let action = make(loaded.as_ref())?;

    let mut fingerprint = None;
    let mut file = match loaded {
        Some(mut file) => {
            let recorded = file.document.photo();
            if !target.placeholder
                && let Some((width, height)) = target.dimensions
                && let Some(recorded) = recorded
                && (recorded.sha256.is_none() || recorded.width.is_none())
            {
                // The photo is on disk now and its size is known: fill in
                // what the file was created without, a cloud-only photo's
                // fingerprint (LIB-9) or a size not yet decoded (#264). If
                // the file names another fingerprint, the photo has changed
                // since (FIL-7), and this size may not be its own.
                let found =
                    photo_fingerprint(target).map_err(|error| io_problem(&error, folder))?;
                let hex = to_hex(&found.0);
                if recorded
                    .sha256
                    .as_deref()
                    .is_none_or(|sha256| sha256 == hex)
                {
                    file.document
                        .fill_in_photo(&hex, width, height)
                        .map_err(|error| Problem::Failed(error.to_string()))?;
                    fingerprint = Some(found);
                }
            }
            file
        }
        None => {
            let (identity, found) = identity(target).map_err(|error| io_problem(&error, folder))?;
            fingerprint = found;
            EditFile::create(&edit_path, EditDocument::new_for_photo(&identity))
        }
    };
    let changed = file
        .document
        .apply(&action, at)
        .map_err(|error| Problem::Failed(error.to_string()))?;
    if !changed {
        return Ok(None);
    }

    let record = file.document.last_change();
    let mut written = finish(file, folder, writer, at, trash)?;
    written.fingerprint = fingerprint;
    written.record = record;
    Ok(Some(written))
}

/// Saves an edit file, or moves it to the Trash when nothing in it is worth
/// keeping (FIL-1), and says what's on disk now. A file that went to the
/// Trash keeps its document in `removed`, for undo to bring back.
pub(crate) fn finish(
    mut file: EditFile,
    folder: &Path,
    writer: Writer,
    at: OffsetDateTime,
    trash: &dyn Fn(&Path) -> io::Result<()>,
) -> Result<Written, Problem> {
    let rating = file.document.rating();
    let tags = file.document.tags();
    if file.document.is_empty() {
        let document = file.document.clone();
        file.remove(trash, writer, at)
            .map_err(|error| save_problem(error, folder))?;
        return Ok(Written {
            state: EditFileState::None,
            stamp: None,
            rating,
            tags,
            fingerprint: None,
            record: None,
            removed: Some(document),
        });
    }
    let edited = !file.document.operations().is_empty();
    file.save(writer, at)
        .map_err(|error| save_problem(error, folder))?;
    let metadata = std::fs::metadata(file.path()).map_err(|error| io_problem(&error, folder))?;
    let stamp = metadata
        .modified()
        .ok()
        .map(|modified| (metadata.len(), FileTime::from(modified)));
    Ok(Written {
        state: EditFileState::Read { edited },
        stamp,
        rating,
        tags,
        fingerprint: None,
        record: None,
        removed: None,
    })
}

/// The identity for a new edit file (edit format: "Photo identity"). A
/// cloud-only photo has no fingerprint or dimensions yet: reading it would
/// download it (LIB-9). Dimensions only come from decoding, never a guess.
fn identity(target: &Target) -> io::Result<(PhotoIdentity, Option<Fingerprint>)> {
    let size = std::fs::metadata(&target.path)?.len();
    let (sha256, dimensions, found) = if target.placeholder {
        (None, None, None)
    } else {
        let found = photo_fingerprint(target)?;
        (Some(to_hex(&found.0)), target.dimensions, Some(found))
    };
    let identity = PhotoIdentity {
        file: target
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        size,
        sha256,
        width: dimensions.map(|(width, _)| width),
        height: dimensions.map(|(_, height)| height),
    };
    Ok((identity, found))
}

/// The photo's fingerprint: the index's, if the file hasn't changed since,
/// or read now. Returned with the size and time it's valid for.
fn photo_fingerprint(target: &Target) -> io::Result<Fingerprint> {
    let metadata = std::fs::metadata(&target.path)?;
    let stamp = (metadata.len(), FileTime::from(metadata.modified()?));
    if let Some((fingerprint, size, modified)) = target.fingerprint
        && (size, modified) == stamp
    {
        return Ok((fingerprint, size, modified));
    }
    Ok((fingerprint_file(&target.path)?, stamp.0, stamp.1))
}

/// A write the system refused counts as a read-only folder only if the
/// folder itself refuses new files: a single read-only edit file doesn't
/// make its folder read-only.
pub(crate) fn io_problem(error: &io::Error, folder: &Path) -> Problem {
    if is_read_only_error(error) && !can_add_files(folder) {
        Problem::ReadOnly
    } else {
        Problem::Failed(error.to_string())
    }
}

pub(crate) fn save_problem(error: SaveError, folder: &Path) -> Problem {
    match error {
        SaveError::Unreadable(_) => Problem::Unreadable,
        SaveError::ChangedOnDisk => Problem::ChangedOnDisk,
        SaveError::Io(error) => io_problem(&error, folder),
        SaveError::Invalid(error) => Problem::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const WRITER: Writer = Writer {
        app: "Seura Photos",
        version: "test",
    };

    fn no_trash(path: &Path) -> io::Result<()> {
        panic!("nothing should go to the Trash: {}", path.display())
    }

    /// A folder with one stand-in JPEG, scanned.
    fn library() -> (tempfile::TempDir, RwLock<Index>, PhotoId) {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
        bytes.extend([7; 4096]);
        fs::write(dir.path().join("IMG_1.jpg"), bytes).unwrap();
        let mut index = Index::new();
        index.add_root(dir.path()).unwrap();
        let root = index.roots()[0].clone();
        index.scan(&root);
        let id = index.photo_ids().next().unwrap();
        (dir, RwLock::new(index), id)
    }

    fn saved(dir: &tempfile::TempDir) -> EditDocument {
        EditDocument::parse(&fs::read(dir.path().join("IMG_1.jpg.seura.json")).unwrap()).unwrap()
    }

    fn change(index: &RwLock<Index>, id: PhotoId, change: Change) -> ChangeReport {
        Index::change_shared(
            index,
            &[id],
            &change,
            WRITER,
            OffsetDateTime::now_utc(),
            &no_trash,
        )
    }

    #[test]
    fn a_downloaded_photo_is_no_longer_recorded_as_cloud_only_lib_9() {
        let (_dir, index, id) = library();
        // On disk, as far as its file says, and the index knows it.
        assert!(!Index::refresh_placeholder(&index, id));
        // Downloaded since the index last looked.
        index.write().unwrap().photo_mut(id).unwrap().placeholder = true;
        assert!(Index::refresh_placeholder(&index, id));
        assert!(!index.read().unwrap().photo(id).unwrap().placeholder);
    }

    #[test]
    fn a_cloud_only_photo_s_file_is_filled_in_once_it_s_on_disk() {
        let (dir, index, id) = library();
        index.write().unwrap().photo_mut(id).unwrap().placeholder = true;

        change(&index, id, Change::Rating(4));
        let photo = saved(&dir).photo().unwrap();
        assert_eq!(photo.file, "IMG_1.jpg");
        assert_eq!(photo.size, 4100);
        // Reading it would download it (LIB-9).
        assert_eq!((photo.sha256, photo.width), (None, None));

        {
            let mut index = index.write().unwrap();
            let photo = index.photo_mut(id).unwrap();
            photo.placeholder = false;
            photo.dimensions = Some((40, 30));
        }
        change(&index, id, Change::AddTag("beach".into()));
        let photo = saved(&dir).photo().unwrap();
        assert_eq!(photo.sha256.unwrap().len(), 64);
        assert_eq!((photo.width, photo.height), (Some(40), Some(30)));
        // The fingerprint is cached for next time.
        assert!(
            index
                .read()
                .unwrap()
                .photo(id)
                .unwrap()
                .fingerprint
                .is_some()
        );
    }

    /// A file written before the photo's size was decoded gets it at the
    /// next change, though it already has the fingerprint (#264).
    #[test]
    fn a_size_decoded_later_is_filled_in_beside_the_fingerprint() {
        let (dir, index, id) = library();
        change(&index, id, Change::Rating(4));
        let photo = saved(&dir).photo().unwrap();
        assert_eq!(photo.sha256.as_ref().map(String::len), Some(64));
        assert_eq!(photo.width, None, "not decoded yet");

        index.write().unwrap().photo_mut(id).unwrap().dimensions = Some((40, 30));
        change(&index, id, Change::AddTag("beach".into()));
        let filled = saved(&dir).photo().unwrap();
        assert_eq!((filled.width, filled.height), (Some(40), Some(30)));
        assert_eq!(filled.sha256, photo.sha256);
        assert_eq!(saved(&dir).history_len(), 2, "filling in isn't a change");
    }

    /// A file naming another fingerprint belongs to the photo as it was
    /// (FIL-7): the size decoded now may not be its own, so it's left out.
    #[test]
    fn a_size_isnt_filled_in_for_a_photo_that_has_changed() {
        let (dir, index, id) = library();
        change(&index, id, Change::Rating(4));
        let path = dir.path().join("IMG_1.jpg.seura.json");
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let other = "a".repeat(64);
        json["photo"]["sha256"] = serde_json::json!(other);
        fs::write(&path, serde_json::to_vec_pretty(&json).unwrap()).unwrap();

        index.write().unwrap().photo_mut(id).unwrap().dimensions = Some((40, 30));
        change(&index, id, Change::AddTag("beach".into()));
        let photo = saved(&dir).photo().unwrap();
        assert_eq!(photo.sha256.as_deref(), Some(other.as_str()));
        assert_eq!(photo.width, None);
    }

    #[test]
    fn the_index_records_what_was_written_so_the_watcher_finds_nothing_new() {
        let (dir, index, id) = library();
        let report = change(&index, id, Change::Rating(3));
        assert_eq!(report.changed, [id]);
        change(&index, id, Change::AddTag("family/kids".into()));

        let metadata = fs::metadata(dir.path().join("IMG_1.jpg.seura.json")).unwrap();
        let index = index.read().unwrap();
        let photo = index.photo(id).unwrap();
        assert_eq!(photo.rating, 3);
        assert_eq!(index.tag(photo.tags[0]), Some("family/kids"));
        assert_eq!(photo.edit_file, EditFileState::Read { edited: false });
        // The stamp a scan compares against: the same, so a rescan after
        // this write reads nothing again.
        assert_eq!(
            photo.edit_file_stamp,
            Some((metadata.len(), FileTime::from(metadata.modified().unwrap())))
        );
    }

    #[test]
    fn a_rescan_reports_only_edit_files_changed_outside_seura_fil_3() {
        let (dir, index, id) = library();
        let root = index.read().unwrap().roots()[0].clone();
        let rescan = || Index::scan_shared(&index, &root, &root).edit_files_changed;
        change(&index, id, Change::Rating(3));
        // Seura's own write isn't reported.
        assert!(rescan().is_empty());
        // Another app's is, once.
        let path = dir.path().join("IMG_1.jpg.seura.json");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("\"rating\": 3", "\"rating\": 5");
        fs::write(&path, text).unwrap();
        assert_eq!(rescan(), [id]);
        assert!(rescan().is_empty());
        assert_eq!(index.read().unwrap().photo(id).unwrap().rating, 5);
    }

    #[test]
    fn an_edit_from_the_editor_goes_through_the_same_path_edt_11() {
        let (dir, index, id) = library();
        change(&index, id, Change::Rating(4));
        let brighter = |ev| Action {
            label: "Brightness".into(),
            edits: vec![Edit::Set(seura_edit::CoreOperation::Exposure(
                seura_edit::Exposure { ev },
            ))],
        };
        let at = OffsetDateTime::now_utc();
        assert_eq!(
            Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash),
            Ok(true)
        );
        let document = saved(&dir);
        assert_eq!(document.rating(), 4);
        assert_eq!(document.operations().len(), 1);
        assert_eq!(
            index.read().unwrap().photo(id).unwrap().edit_file,
            EditFileState::Read { edited: true }
        );
        // The same setting again changes nothing, and writes nothing.
        assert_eq!(
            Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash),
            Ok(false)
        );
        // A file that can't be read is never overwritten (CLAUDE.md rule 4).
        fs::write(dir.path().join("IMG_1.jpg.seura.json"), "{").unwrap();
        assert_eq!(
            Index::edit_photo(&index, id, &brighter(1.0), WRITER, at, &no_trash),
            Err(Problem::Unreadable)
        );
        assert_eq!(
            fs::read(dir.path().join("IMG_1.jpg.seura.json")).unwrap(),
            b"{"
        );
    }

    fn brighter(ev: f64) -> Action {
        Action {
            label: "Brightness".into(),
            edits: vec![Edit::Set(seura_edit::CoreOperation::Exposure(
                seura_edit::Exposure { ev },
            ))],
        }
    }

    fn step(
        index: &RwLock<Index>,
        id: PhotoId,
        undo: bool,
        kept: &mut Option<EditDocument>,
    ) -> Result<Step, Problem> {
        let trash = |path: &Path| fs::remove_file(path);
        Index::step_photo(
            index,
            id,
            undo,
            kept,
            WRITER,
            OffsetDateTime::now_utc(),
            &trash,
        )
    }

    #[test]
    fn the_editor_undoes_and_redoes_the_photo_s_own_history_edt_9() {
        let (dir, index, id) = library();
        let at = OffsetDateTime::now_utc();
        let mut kept = None;
        // A rating from the Library, then brightness from the Editor: one
        // history, shared.
        change(&index, id, Change::Rating(4));
        Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash).unwrap();

        assert_eq!(
            step(&index, id, true, &mut kept),
            Ok(Step::Done("Brightness".into()))
        );
        assert!(saved(&dir).operations().is_empty());
        assert_eq!(
            step(&index, id, true, &mut kept),
            Ok(Step::Done("Rating".into()))
        );
        assert_eq!(index.read().unwrap().photo(id).unwrap().rating, 0);
        // Nothing left but history: the file went to the Trash, and is kept
        // here for redo to write back.
        assert!(!dir.path().join("IMG_1.jpg.seura.json").exists());
        assert!(kept.is_some());
        assert_eq!(step(&index, id, true, &mut kept), Ok(Step::Nothing));

        assert_eq!(
            step(&index, id, false, &mut kept),
            Ok(Step::Done("Rating".into()))
        );
        assert!(kept.is_none());
        assert_eq!(saved(&dir).rating(), 4);
        assert_eq!(
            step(&index, id, false, &mut kept),
            Ok(Step::Done("Brightness".into()))
        );
        assert_eq!(saved(&dir).operations().len(), 1);
        assert_eq!(
            index.read().unwrap().photo(id).unwrap().edit_file,
            EditFileState::Read { edited: true }
        );
        assert_eq!(step(&index, id, false, &mut kept), Ok(Step::Nothing));
    }

    #[test]
    fn undo_survives_a_restart_edt_9() {
        let (dir, index, id) = library();
        let at = OffsetDateTime::now_utc();
        Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash).unwrap();
        Index::edit_photo(&index, id, &brighter(1.0), WRITER, at, &no_trash).unwrap();
        assert_eq!(
            step(&index, id, true, &mut None),
            Ok(Step::Done("Brightness".into()))
        );
        // Nothing in memory: the file alone has what's needed.
        let mut kept = None;
        assert_eq!(
            step(&index, id, false, &mut kept),
            Ok(Step::Done("Brightness".into()))
        );
        assert_eq!(saved(&dir).undo_steps(), 2);
    }

    #[test]
    fn a_history_changed_by_another_app_is_discarded_not_applied() {
        let (dir, index, id) = library();
        let at = OffsetDateTime::now_utc();
        Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash).unwrap();
        // Another app sets brightness without recording it in the history.
        let path = dir.path().join("IMG_1.jpg.seura.json");
        let text = fs::read_to_string(&path).unwrap().replacen("0.5", "2.0", 1);
        fs::write(&path, text).unwrap();
        assert_eq!(step(&index, id, true, &mut None), Ok(Step::Discarded));
        let document = saved(&dir);
        assert_eq!(document.history_len(), 0);
        // The other app's setting stays.
        assert_eq!(
            document.core(seura_edit::CoreOpId::Exposure),
            Some(seura_edit::CoreOperation::Exposure(seura_edit::Exposure {
                ev: 2.0
            }))
        );
    }

    fn revert(index: &RwLock<Index>, id: PhotoId) -> Result<bool, Problem> {
        revert_kept(index, id, &mut None)
    }

    fn revert_kept(
        index: &RwLock<Index>,
        id: PhotoId,
        kept: &mut Option<EditDocument>,
    ) -> Result<bool, Problem> {
        let trash = |path: &Path| fs::remove_file(path);
        Index::edit_photo_with(
            index,
            id,
            kept,
            |loaded| revert_action(loaded.map(|file| &file.document)),
            WRITER,
            OffsetDateTime::now_utc(),
            &trash,
        )
    }

    #[test]
    fn a_change_that_empties_the_file_can_still_be_undone_edt_10() {
        let (dir, index, id) = library();
        let path = dir.path().join("IMG_1.jpg.seura.json");
        let trash = |path: &Path| fs::remove_file(path);
        let edit = |ev, kept: &mut Option<EditDocument>| {
            Index::edit_photo_with(
                &index,
                id,
                kept,
                |_| brighter(ev),
                WRITER,
                OffsetDateTime::now_utc(),
                &trash,
            )
        };
        let mut kept = None;
        edit(0.5, &mut kept).unwrap();

        // Reverted, nothing's left: the file goes, and the Editor keeps it.
        assert_eq!(revert_kept(&index, id, &mut kept), Ok(true));
        assert!(!path.exists());
        assert_eq!(
            step(&index, id, true, &mut kept),
            Ok(Step::Done(REVERT.into()))
        );
        assert_eq!(saved(&dir).operations().len(), 1);

        // Brightness back to 0: the same, and the next change goes on from
        // the history rather than starting a new one.
        edit(0.0, &mut kept).unwrap();
        assert!(!path.exists());
        edit(1.0, &mut kept).unwrap();
        assert!(kept.is_none());
        // The undone revert went with the next change, as the format says.
        assert_eq!(saved(&dir).history_len(), 3);
        assert_eq!(
            step(&index, id, true, &mut kept),
            Ok(Step::Done("Brightness".into()))
        );
        assert_eq!(
            step(&index, id, true, &mut kept),
            Ok(Step::Done("Brightness".into()))
        );
        assert_eq!(
            saved(&dir).core(seura_edit::CoreOpId::Exposure),
            Some(seura_edit::CoreOperation::Exposure(seura_edit::Exposure {
                ev: 0.5
            }))
        );
    }

    #[test]
    fn revert_removes_seura_s_edits_and_keeps_the_rest_edt_10() {
        let (dir, index, id) = library();
        let at = OffsetDateTime::now_utc();
        change(&index, id, Change::Rating(4));
        change(&index, id, Change::AddTag("beach".into()));
        Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash).unwrap();
        // Another app's operation, and one of Seura's turned off.
        let path = dir.path().join("IMG_1.jpg.seura.json");
        let mut root: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let operations = root["operations"].as_array_mut().unwrap();
        operations.push(serde_json::json!({
            "id": "seura.contrast", "version": 1, "params": { "amount": 30 }, "enabled": false
        }));
        operations.push(serde_json::json!({
            "id": "com.example.grain", "version": 1, "params": { "size": 2 }, "group": "effects"
        }));
        fs::write(&path, serde_json::to_vec_pretty(&root).unwrap()).unwrap();

        assert_eq!(revert(&index, id), Ok(true));
        let document = saved(&dir);
        let ids: Vec<_> = document.operations().into_iter().map(|op| op.id).collect();
        assert_eq!(ids, ["seura.contrast", "com.example.grain"]);
        assert_eq!(document.rating(), 4);
        assert_eq!(document.tags(), ["beach"]);
        assert_eq!(document.history_len(), 4);
        // Nothing of Seura's left on: a second revert changes nothing.
        assert_eq!(revert(&index, id), Ok(false));

        // One change in the history, so undo brings the edits back (EDT-10).
        assert_eq!(
            step(&index, id, true, &mut None),
            Ok(Step::Done(REVERT.into()))
        );
        assert_eq!(
            saved(&dir).core(seura_edit::CoreOpId::Exposure),
            Some(seura_edit::CoreOperation::Exposure(seura_edit::Exposure {
                ev: 0.5
            }))
        );
    }

    #[test]
    fn reverting_an_unedited_photo_writes_nothing() {
        let (dir, index, id) = library();
        assert_eq!(revert(&index, id), Ok(false));
        assert!(!dir.path().join("IMG_1.jpg.seura.json").exists());
        change(&index, id, Change::Rating(2));
        let before = fs::read(dir.path().join("IMG_1.jpg.seura.json")).unwrap();
        assert_eq!(revert(&index, id), Ok(false));
        assert_eq!(
            fs::read(dir.path().join("IMG_1.jpg.seura.json")).unwrap(),
            before
        );
    }

    #[test]
    fn undo_leaves_files_it_can_t_change_alone() {
        let (dir, index, id) = library();
        let at = OffsetDateTime::now_utc();
        Index::edit_photo(&index, id, &brighter(0.5), WRITER, at, &no_trash).unwrap();
        let path = dir.path().join("IMG_1.jpg.seura.json");
        // In a read-only folder (TAG-7).
        let folder = index.read().unwrap().photo(id).unwrap().folder;
        index.write().unwrap().set_read_only(folder, true);
        let before = fs::read(&path).unwrap();
        assert_eq!(step(&index, id, true, &mut None), Err(Problem::ReadOnly));
        assert_eq!(fs::read(&path).unwrap(), before);
        index.write().unwrap().set_read_only(folder, false);
        // Unreadable: never overwritten (CLAUDE.md rule 4).
        fs::write(&path, "{").unwrap();
        assert_eq!(step(&index, id, true, &mut None), Err(Problem::Unreadable));
        assert_eq!(fs::read(&path).unwrap(), b"{");
    }

    #[test]
    fn a_change_that_changes_nothing_writes_nothing() {
        let (dir, index, id) = library();
        assert_eq!(
            change(&index, id, Change::Rating(0)),
            ChangeReport::default()
        );
        assert_eq!(
            change(&index, id, Change::RemoveTag("beach".into())),
            ChangeReport::default()
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_photo_no_longer_in_the_library_is_reported() {
        let (_dir, index, _id) = library();
        let gone = PhotoId(99);
        assert_eq!(
            change(&index, gone, Change::Rating(2)).problems,
            [(gone, Problem::Gone)]
        );
    }

    #[test]
    fn a_typed_tag_takes_the_library_s_existing_form_tag_2() {
        let (dir, index, id) = library();
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
        bytes.extend([8; 4096]);
        fs::write(dir.path().join("IMG_2.jpg"), bytes).unwrap();
        let root = index.read().unwrap().roots()[0].clone();
        index.write().unwrap().scan(&root);
        let other = index
            .read()
            .unwrap()
            .photo_ids()
            .find(|other| *other != id)
            .unwrap();

        change(&index, id, Change::AddTag(" Straße/ ".into()));
        change(&index, other, Change::AddTag("STRASSE".into()));
        let tags = |photo: &str| {
            EditDocument::parse(&fs::read(dir.path().join(format!("{photo}.seura.json"))).unwrap())
                .unwrap()
                .tags()
        };
        assert_eq!(tags("IMG_1.jpg"), ["Straße"]);
        assert_eq!(tags("IMG_2.jpg"), ["Straße"]);

        // Removing matches the same way.
        change(&index, other, Change::AddTag("beach".into()));
        change(&index, other, Change::RemoveTag("strasse".into()));
        assert_eq!(tags("IMG_2.jpg"), ["beach"]);
        // Nothing to add from only spaces and slashes.
        assert_eq!(
            change(&index, id, Change::AddTag(" / ".into())),
            ChangeReport::default()
        );
    }
}
