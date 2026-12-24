//! The library as the app holds it: the index, the thumbnail cache, and the
//! workers that fill it (technical design, sections 3 and 4).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use seura_library::{
    Action, ApplyEdits, Change, ChangeReport, CleanupReport, CleanupScope, Filter, FolderId,
    History, Index, Marks, NewPhotos, Outcome, PhotoId, Problem, SWEEP_AFTER, Scope, Settings,
    SettingsFile, Settled, ThumbnailCache, ThumbnailWorkers, UndoReport, Watcher, move_to_trash,
};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

use crate::downloads::{Downloaded, Downloads};
use crate::synced::{Removal, Trashed};

/// How long additions must have stopped before the banner offers them (REV-1).
const NEW_PHOTOS_QUIET: Duration = Duration::from_secs(60);

pub struct Library {
    pub index: RwLock<Index>,
    /// Photos found since the last launch, for the banner (REV-1).
    pub new_photos: Mutex<NewPhotos>,
    /// The launch's scan can be compared with a snapshot of the same
    /// folders. Without one, such as on first run or after clearing the
    /// cache, every photo would look new (REV-1).
    compare_launch: bool,
    /// Held while scanning: one scan at a time, so a scan never removes a
    /// photo another just found. The index itself is locked one folder at
    /// a time, so browsing goes on meanwhile.
    scanning: Mutex<()>,
    /// How far the current scan and thumbnail pass has got (LIB-3).
    progress: Mutex<Progress>,
    /// Watches the library folders while the app runs (LIB-4).
    watcher: Mutex<Option<Watcher>>,
    /// Enhance's downloads, one at a time (BRW-10).
    downloads: Downloads,
    /// Where the cache is, and the workers filling it; replaced together
    /// when the cache moves. Taken after the index's lock, never before it.
    store: RwLock<Store>,
    /// Thumbnails finished since the UI was last told, sent together by
    /// [`Library::send_thumbnails`]: one event per thumbnail flooded the UI
    /// during a large first scan, so clicking a folder waited for them all.
    ready: Mutex<Vec<ThumbnailReady>>,
    /// The session's last actions, for undo and redo (BRW-11). Held while
    /// tags and ratings are written, so two changes never interleave on a
    /// photo.
    history: Mutex<History>,
    /// The edits last copied (PRE-1).
    copied: Mutex<Option<Copied>>,
    /// Photos marked for deletion (REV-4). Taken after the index's lock,
    /// never before it.
    marks: Mutex<Marks>,
    /// When decoding first learned something the saved index doesn't have,
    /// such as a date taken; `None` when it's all saved (#99).
    unsaved_details: Mutex<Option<Instant>>,
}

struct Store {
    cache: PathBuf,
    thumbnails: ThumbnailCache,
    workers: ThumbnailWorkers,
}

impl Store {
    fn open<R: Runtime>(app: &AppHandle<R>, cache: &Path) -> Store {
        let handle = app.clone();
        Store::start(cache, move |id, outcome| finished(&handle, id, outcome))
    }

    /// `done` is called on a worker thread when a thumbnail job ends.
    fn start(cache: &Path, done: impl Fn(PhotoId, Outcome) + Send + Sync + 'static) -> Store {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1));
        // Edited photos' thumbnails show their edits (BRW-1).
        let thumbnails = ThumbnailCache::new(cache)
            .with_edits(ApplyEdits(std::sync::Arc::new(crate::gpu::apply_edits)));
        let workers = ThumbnailWorkers::start(thumbnails, threads, done);
        Store {
            cache: cache.to_path_buf(),
            thumbnails: ThumbnailCache::new(cache),
            workers,
        }
    }
}

/// Thumbnails finished, or that can't be made, since the last of these.
#[derive(Clone, Debug, Serialize, Type, Event)]
pub struct ThumbnailsReady(pub Vec<ThumbnailReady>);

/// The UI hears about finished thumbnails this often at most.
pub const THUMBNAILS_INTERVAL: Duration = Duration::from_millis(100);

/// A thumbnail finished, or can't be made.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailReady {
    pub id: u32,
    /// The photo is only in the cloud and has no thumbnail yet (LIB-9).
    pub cloud_only: bool,
    /// The system can't decode the photo's format: HEIC on Windows without
    /// Microsoft's extensions (decision 0014).
    pub needs_codec: bool,
    pub failed: bool,
}

/// The edits last copied, and the photo they came from (PRE-1).
#[derive(Clone, Debug)]
pub struct Copied {
    pub name: String,
    pub edits: seura_edit::CopiedEdits,
}

/// What copying a photo's edits did (PRE-1). Only `Copied` changes what's
/// held.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CopiedResult {
    Copied {
        name: String,
    },
    NoEdits {
        name: String,
    },
    /// Its edit file can't be read (FIL-4).
    Unreadable {
        name: String,
    },
    /// It's no longer in the library.
    Gone,
}

/// The library's folders or photos changed, after a scan.
#[derive(Clone, Debug, Serialize, Type, Event)]
pub struct LibraryChanged;

/// Enhance's download of a cloud-only photo started or ended (BRW-10).
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceDownload {
    pub id: u32,
    pub downloading: bool,
    /// Which download of how many, counting from 1.
    pub at: u32,
    pub total: u32,
    /// For a selection, which shows its progress and Stop; one photo's tile
    /// is enough for itself.
    pub batch: bool,
}

/// What Enhance with downloads did, in numbers of photos.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceReport {
    /// In a read-only folder (TAG-7).
    pub read_only: u32,
    /// Their edit file can't be read, so it's left alone (FIL-4).
    pub unreadable: u32,
    /// Couldn't be changed for another reason, such as a full drive.
    pub failed: u32,
    /// In the cloud, and the download failed or took too long.
    pub not_downloaded: u32,
    /// In the cloud, and not enhanced because the user stopped.
    pub stopped: u32,
    /// The user stopped during a download. Seura stopped waiting, but its
    /// read goes on, so the photo may arrive anyway, not enhanced.
    pub still_downloading: bool,
}

/// How far scanning has got, for the status bar (LIB-3): first looking for
/// photos in a library folder, then making their thumbnails. All empty and
/// zero when there's nothing to do.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    /// The library folder being scanned, by name.
    pub scanning: Option<String>,
    /// Thumbnails made (or found in the cache) in this pass.
    pub done: u32,
    /// Thumbnails asked for in this pass.
    pub total: u32,
}

#[derive(Default)]
struct Progress {
    scanning: Option<String>,
    /// Thumbnail jobs added since the queue was last empty.
    total: usize,
    last_sent: Option<Instant>,
}

/// What decoding learns is saved as soon as the thumbnails are done, and at
/// most this often while they're being made, so stopping the app without
/// quitting loses no more than this (#99). A snapshot of a large library
/// takes a moment, so not after every thumbnail.
const SAVE_DETAILS_EVERY: Duration = Duration::from_secs(30);

/// Progress is sent at most this often while thumbnails are being made.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// The settings file, as the app holds it (SET-3).
pub struct AppSettings(pub Mutex<SettingsFile>);

impl AppSettings {
    /// Settings as on a first run, in memory only until Get started saves
    /// them (CLN-2, SET-1), with the caches still to tidy at a later launch
    /// (decision 0013). Settings that couldn't be read are gone too, so
    /// changes are saved again.
    pub fn start_again(&self, seura: &Path, leftover_caches: Vec<PathBuf>) {
        *self.0.lock().expect("settings lock") = SettingsFile::new(
            seura,
            Settings {
                leftover_caches,
                ..Settings::default()
            },
        );
    }
}

impl EnhanceReport {
    fn add(&mut self, report: &ChangeReport) {
        for (_, problem) in &report.problems {
            match problem {
                Problem::ReadOnly => self.read_only += 1,
                Problem::Unreadable => self.unreadable += 1,
                _ => self.failed += 1,
            }
        }
    }
}

/// The index saved in the cache, if it's of these library folders, or an
/// empty one of them; and whether it was saved. The folders are resolved as
/// Add Folder resolves them (#255).
pub fn saved_index(cache: &Path, folders: &[PathBuf]) -> (Index, bool) {
    let mut folders: Vec<PathBuf> = folders
        .iter()
        .map(|folder| seura_library::resolve_root(folder))
        .collect();
    folders.sort();
    folders.dedup();
    match Index::load_snapshot(cache).filter(|index| index.roots() == folders) {
        Some(index) => (index, true),
        None => (Index::with_roots(folders), false),
    }
}

impl Library {
    /// Loads the index snapshot from the cache (PRF-1) and starts the
    /// thumbnail workers, one fewer than the processor's threads. The
    /// library folders come from the settings, resolved as Add Folder
    /// resolves them, so a folder saved through a link sees live changes
    /// (#255); a snapshot of other folders is set aside, which only costs a
    /// full scan.
    pub fn open<R: Runtime>(
        app: &AppHandle<R>,
        seura: &Path,
        cache: &Path,
        folders: &[PathBuf],
    ) -> Library {
        let (index, compare_launch) = saved_index(cache, folders);
        Library::with(index, Store::open(app, cache), compare_launch, seura)
    }

    fn with(index: Index, store: Store, compare_launch: bool, seura: &Path) -> Library {
        Library {
            index: RwLock::new(index),
            new_photos: Mutex::new(NewPhotos::default()),
            compare_launch,
            scanning: Mutex::new(()),
            progress: Mutex::new(Progress::default()),
            watcher: Mutex::new(None),
            downloads: Downloads::default(),
            store: RwLock::new(store),
            ready: Mutex::new(Vec::new()),
            history: Mutex::new(History::default()),
            copied: Mutex::new(None),
            marks: Mutex::new(Marks::load(seura)),
            unsaved_details: Mutex::new(None),
        }
    }

    /// Changes photos' tags or rating, writing their edit files through the
    /// one path for the Library's writes (M3 slice 1), then saves the index
    /// and tells the UI.
    pub fn change<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
        change: &Change,
    ) -> ChangeReport {
        // Rotate and Enhance work out each photo's action from its own
        // edits and pixels (BRW-10).
        let quick = |photo: &std::path::Path,
                     cloud_only: bool,
                     _: Option<(u32, u32)>,
                     loaded: Option<&seura_edit::EditFile>| {
            crate::editor::quick_action(change, photo, cloud_only, loaded)
        };
        let make: Option<seura_library::MakeAction<'_>> =
            matches!(change, Change::Rotate { .. } | Change::Enhance).then_some(&quick);
        self.change_made(app, ids, change, make)
    }

    /// Copies a photo's edits to paste later (PRE-1), replacing what was
    /// copied before. They stay in memory: not on the system clipboard, and
    /// gone when the app quits. A photo with no edits leaves that as it was.
    pub fn copy_edits(&self, id: PhotoId) -> CopiedResult {
        match self.edits_of(id) {
            Ok((name, Some(edits))) => {
                *self.copied.lock().expect("copied lock") = Some(Copied {
                    name: name.clone(),
                    edits,
                });
                CopiedResult::Copied { name }
            }
            Ok((name, None)) => CopiedResult::NoEdits { name },
            Err(result) => result,
        }
    }

    /// A photo's name and what can be copied from its edits, if anything,
    /// for copying (PRE-1) or saving a preset (PRE-3). The error is
    /// [`CopiedResult::Gone`] or [`CopiedResult::Unreadable`].
    pub fn edits_of(
        &self,
        id: PhotoId,
    ) -> Result<(String, Option<seura_edit::CopiedEdits>), CopiedResult> {
        let (path, name, upright) = {
            let index = self.index.read().expect("index lock");
            let photo = index.photo(id).ok_or(CopiedResult::Gone)?;
            let (name, upright) = (photo.name.to_string(), photo.dimensions);
            (index.path(id).ok_or(CopiedResult::Gone)?, name, upright)
        };
        match seura_edit::EditFile::load(&seura_edit::edit_file_path(&path)) {
            Err(_) => Err(CopiedResult::Unreadable { name }),
            Ok(file) => {
                let edits =
                    file.and_then(|file| seura_edit::CopiedEdits::of(&file.document, upright));
                Ok((name, edits))
            }
        }
    }

    /// What was last copied, if anything.
    pub fn copied(&self) -> Option<Copied> {
        self.copied.lock().expect("copied lock").clone()
    }

    /// Pastes what was copied onto photos, as one action to undo (PRE-1,
    /// PRE-2; BRW-11). `None` if nothing was. A photo only in the cloud is
    /// never downloaded for this (LIB-9); one on the computer whose size
    /// isn't known yet is read for it. Also says how many kept their crop and
    /// rotation because their shape was needed and isn't known.
    pub fn paste<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
        groups: seura_edit::PasteGroups,
    ) -> Option<(ChangeReport, u32)> {
        let copied = self.copied()?.edits;
        Some(self.paste_edits(app, ids, &copied, groups, &Change::Paste))
    }

    /// Applies a preset to photos, as a paste of the stages it holds, and as
    /// one action to undo (PRE-4; BRW-11). Nothing is downloaded (LIB-9).
    pub fn apply_preset<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
        name: &str,
        copied: &seura_edit::CopiedEdits,
        groups: seura_edit::PasteGroups,
    ) -> (ChangeReport, u32) {
        self.paste_edits(app, ids, copied, groups, &Change::Preset(name.into()))
    }

    /// Pastes `copied`'s `groups` onto photos as `change`, and says how many
    /// kept their crop and rotation because their shape was needed and
    /// isn't known.
    fn paste_edits<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
        copied: &seura_edit::CopiedEdits,
        groups: seura_edit::PasteGroups,
        change: &Change,
    ) -> (ChangeReport, u32) {
        let kept = std::cell::Cell::new(0);
        let make = |photo: &std::path::Path,
                    cloud_only: bool,
                    dimensions: Option<(u32, u32)>,
                    loaded: Option<&seura_edit::EditFile>| {
            let dimensions = match dimensions {
                None if copied.needs_shape(groups) && !cloud_only => {
                    let decoded =
                        seura_image::decode_linear(photo, Some(seura_image::GUIDE_LONG_EDGE))
                            .map_err(|error| Problem::Failed(error.to_string()))?;
                    Some((decoded.width, decoded.height))
                }
                dimensions => dimensions,
            };
            let mut pasted = seura_edit::paste_action(
                copied,
                groups,
                loaded.map(|file| &file.document),
                dimensions,
            );
            if pasted.kept_geometry {
                kept.set(kept.get() + 1);
            }
            pasted.action.label = change.label().into();
            Ok(pasted.action)
        };
        let report = self.change_made(app, ids, change, Some(&make));
        (report, kept.get())
    }

    /// Makes a change through the one path for the Library's writes, as one
    /// action to undo, then saves the index and tells the UI.
    fn change_made<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
        change: &Change,
        make: Option<seura_library::MakeAction<'_>>,
    ) -> ChangeReport {
        let trashed = Trashed::default();
        let report = {
            let mut history = self.history.lock().expect("history lock");
            let (report, action) = Index::change_recorded_with(
                &self.index,
                ids,
                change,
                make,
                crate::editor::WRITER,
                time::OffsetDateTime::now_utc(),
                &|path| trashed.trash(path),
            );
            history.record(action);
            crate::menu::history_changed(app, history.next_undo(), history.next_redo());
            report
        };
        if !report.changed.is_empty() || !report.problems.is_empty() {
            self.save();
            let _ = LibraryChanged.emit(app);
        }
        trashed.explain(app, Removal::of(change));
        report
    }

    /// Records a photo's upright size, learned by decoding it for the Viewer
    /// or a review, before its thumbnail may have been made (#264). It's
    /// saved with the index's other details (#99).
    pub fn learned_dimensions(&self, id: PhotoId, dimensions: (u32, u32)) {
        let new = self
            .index
            .write()
            .expect("index lock")
            .record_dimensions(id, dimensions);
        if new {
            self.unsaved_details
                .lock()
                .expect("unsaved lock")
                .get_or_insert_with(Instant::now);
        }
    }

    /// After reading a cloud-only photo, which downloads it (LIB-9): the
    /// grid's badge follows at once, without waiting for the watcher, and a
    /// tile with no thumbnail gets one.
    pub fn downloaded<R: Runtime>(&self, app: &AppHandle<R>, id: PhotoId) {
        if Index::refresh_placeholder(&self.index, id) {
            self.save();
            self.queue_all(app);
            let _ = LibraryChanged.emit(app);
        }
    }

    /// Enhances photos, downloading those in the cloud one at a time and
    /// enhancing each as it arrives (BRW-10, LIB-9). Photos already on the
    /// computer go first. The whole is one action to undo, recorded once
    /// it's over, covering the photos it enhanced. One batch at a time: a
    /// later one waits its turn, and Stop stops those waiting too.
    pub fn enhance_downloading<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
    ) -> EnhanceReport {
        let ticket = self.downloads.ticket();
        let _turn = self.downloads.turn();
        let (cloud, here) = self.cloud_and_here(app, ids);
        let mut result = EnhanceReport::default();
        let (mut action, report) = self.enhance_part(app, &here);
        result.add(&report);
        self.download_each(
            app,
            &cloud,
            ids.len() > 1,
            ticket,
            &mut result,
            |id, result| {
                let (part, report) = self.enhance_part(app, &[id]);
                action.absorb(part);
                result.add(&report);
            },
        );
        let mut history = self.history.lock().expect("history lock");
        history.record(action);
        crate::menu::history_changed(app, history.next_undo(), history.next_redo());
        result
    }

    /// Downloads those of these photos that are in the cloud, one at a time,
    /// so that they can go to the Recycle Bin or Trash (REV-4, BRW-9). Only
    /// after the user has confirmed deleting them. Stop works as for Enhance.
    pub fn download_photos<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
    ) -> EnhanceReport {
        let ticket = self.downloads.ticket();
        let _turn = self.downloads.turn();
        let (cloud, _) = self.cloud_and_here(app, ids);
        let mut result = EnhanceReport::default();
        self.download_each(app, &cloud, true, ticket, &mut result, |_, _| {});
        result
    }

    /// Fetches these photos ahead of a review, replacing any list before
    /// (REV-2, LIB-9). One worker, so they come one at a time. A read can't
    /// be cancelled, so one in progress finishes before the new list begins.
    pub fn download_ahead<R: Runtime>(&self, app: &AppHandle<R>, ids: Vec<u32>) {
        if !self.downloads.ahead.want(ids) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let library = app.state::<Library>();
            while let Some(id) = library.downloads.ahead.next() {
                let id = PhotoId::new(id);
                library.downloaded(&app, id);
                let path = {
                    let index = library.index.read().expect("index lock");
                    index
                        .photo(id)
                        .filter(|photo| photo.placeholder)
                        .and_then(|_| index.path(id))
                };
                let Some(path) = path else { continue };
                if crate::downloads::download(path, || false) == Downloaded::Yes {
                    library.downloaded(&app, id);
                }
            }
        });
    }

    /// These photos split into those to download and those already here.
    /// Nothing can be changed in a read-only folder, so nothing there is
    /// downloaded.
    fn cloud_and_here<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
    ) -> (Vec<PhotoId>, Vec<PhotoId>) {
        for &id in ids {
            self.downloaded(app, id);
        }
        let index = self.index.read().expect("index lock");
        ids.iter().partition(|id| {
            index.photo(**id).is_some_and(|photo| {
                photo.placeholder
                    && !index
                        .folder(photo.folder)
                        .is_some_and(|folder| folder.read_only)
            })
        })
    }

    /// Downloads photos one at a time, calling `arrived` for each, and
    /// reports what didn't arrive. Announced for the progress message and
    /// Stop when `batch`.
    fn download_each<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        cloud: &[PhotoId],
        batch: bool,
        ticket: u64,
        result: &mut EnhanceReport,
        mut arrived: impl FnMut(PhotoId, &mut EnhanceReport),
    ) {
        let total = cloud.len() as u32;
        for (done, &id) in cloud.iter().enumerate() {
            if self.downloads.stopped(ticket) {
                result.stopped = total - done as u32;
                break;
            }
            let Some(path) = self.index.read().expect("index lock").path(id) else {
                result.failed += 1;
                continue;
            };
            let event = |downloading| EnhanceDownload {
                id: id.value(),
                downloading,
                at: done as u32 + 1,
                total,
                batch,
            };
            let _ = event(true).emit(app);
            let outcome = crate::downloads::download(path, || self.downloads.stopped(ticket));
            let _ = event(false).emit(app);
            match outcome {
                Downloaded::Yes => {
                    self.downloaded(app, id);
                    arrived(id, result);
                }
                Downloaded::Failed => result.not_downloaded += 1,
                Downloaded::Stopped => {
                    result.stopped = total - done as u32;
                    result.still_downloading = true;
                    break;
                }
            }
        }
    }

    /// Enhances photos that are on the computer, without recording the
    /// action, then saves the index and tells the UI, so their thumbnails
    /// follow one by one.
    fn enhance_part<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
    ) -> (seura_library::Action, ChangeReport) {
        // A photo just read is on the computer, whatever its attributes say
        // so far.
        let make = |photo: &std::path::Path,
                    _: bool,
                    _: Option<(u32, u32)>,
                    loaded: Option<&seura_edit::EditFile>| {
            crate::editor::quick_action(&Change::Enhance, photo, false, loaded)
        };
        let (report, action) = {
            let _history = self.history.lock().expect("history lock");
            Index::change_recorded_with(
                &self.index,
                ids,
                &Change::Enhance,
                Some(&make),
                crate::editor::WRITER,
                time::OffsetDateTime::now_utc(),
                &move_to_trash,
            )
        };
        if !report.changed.is_empty() || !report.problems.is_empty() {
            self.save();
            let _ = LibraryChanged.emit(app);
        }
        (action, report)
    }

    /// Stops Enhance's downloads: see [`Downloads::stop`].
    pub fn stop_downloads(&self) {
        self.downloads.stop();
    }

    /// Changes one photo's edits from the Editor (EDT-11), through the same
    /// path, then saves the index and tells the UI, so the grid's badges
    /// follow. Not one of the Library's actions to undo: the photo's own
    /// history has it (EDT-9). The action is made from the edit file as
    /// loaded, for revert (EDT-10); `kept` is the Editor's: see
    /// [`Index::edit_photo_with`]. Returns whether anything changed.
    pub fn edit_with<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        id: PhotoId,
        kept: &mut Option<seura_edit::EditDocument>,
        make: impl FnOnce(Option<&seura_edit::EditFile>) -> seura_edit::Action,
    ) -> Result<bool, Problem> {
        // One write at a time, as with the Library's changes.
        let trashed = Trashed::default();
        let changed = {
            let _history = self.history.lock().expect("history lock");
            Index::edit_photo_with(
                &self.index,
                id,
                kept,
                make,
                crate::editor::WRITER,
                time::OffsetDateTime::now_utc(),
                &|path| trashed.trash(path),
            )?
        };
        if changed {
            self.save();
            let _ = LibraryChanged.emit(app);
        }
        trashed.explain(app, Removal::Other);
        Ok(changed)
    }

    /// Undoes or redoes the last change in one photo's own history, from
    /// the Editor (EDT-9), then saves the index and tells the UI. `kept` is
    /// the Editor's: see [`Index::step_photo`].
    pub fn step_edit<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        id: PhotoId,
        undo: bool,
        kept: &mut Option<seura_edit::EditDocument>,
    ) -> Result<seura_edit::Step, Problem> {
        // One write at a time, as with the Library's changes.
        let trashed = Trashed::default();
        let step = {
            let _history = self.history.lock().expect("history lock");
            Index::step_photo(
                &self.index,
                id,
                undo,
                kept,
                crate::editor::WRITER,
                time::OffsetDateTime::now_utc(),
                &|path| trashed.trash(path),
            )?
        };
        if step != seura_edit::Step::Nothing {
            self.save();
            let _ = LibraryChanged.emit(app);
        }
        trashed.explain(app, Removal::Other);
        Ok(step)
    }

    /// Names the Library's next undo and redo in the Edit menu again, after
    /// the Editor named its own (BRW-11).
    pub fn show_history<R: Runtime>(&self, app: &AppHandle<R>) {
        let history = self.history.lock().expect("history lock");
        crate::menu::history_changed(app, history.next_undo(), history.next_redo());
    }

    /// Undoes the last action, whatever is selected now (BRW-11). `None`
    /// when there's nothing to undo.
    pub fn undo<R: Runtime>(&self, app: &AppHandle<R>) -> Option<UndoReport> {
        self.step(app, true)
    }

    /// Redoes the last action undone.
    pub fn redo<R: Runtime>(&self, app: &AppHandle<R>) -> Option<UndoReport> {
        self.step(app, false)
    }

    fn step<R: Runtime>(&self, app: &AppHandle<R>, undo: bool) -> Option<UndoReport> {
        let trashed = Trashed::default();
        let trash = |path: &Path| trashed.trash(path);
        let report = {
            let mut history = self.history.lock().expect("history lock");
            let now = time::OffsetDateTime::now_utc();
            let report = if history.next_is_unmark(undo) {
                history.step_unmark(undo, |ids, marked| self.restore_marks(ids, marked))
            } else if undo {
                history.undo(&self.index, crate::editor::WRITER, now, &trash)
            } else {
                history.redo(&self.index, crate::editor::WRITER, now, &trash)
            };
            crate::menu::history_changed(app, history.next_undo(), history.next_redo());
            report
        };
        if report.as_ref().is_some_and(|report| report.done > 0) {
            self.save();
            let _ = LibraryChanged.emit(app);
        }
        trashed.explain(app, Removal::Other);
        report
    }

    /// Starts watching the library folders for changes (LIB-4), ignoring
    /// Seura's own cache in case it's inside one. Called again when the
    /// cache moves, so the new place is the one ignored.
    pub fn start_watching<R: Runtime>(&self, app: &AppHandle<R>) {
        let cache = self.store.read().expect("store lock").cache.clone();
        let handle = app.clone();
        let watcher = Watcher::start(vec![cache], move |folders| {
            if let Some(library) = handle.try_state::<Library>() {
                library.changed(&handle, &folders);
            }
        });
        // Without a watcher, changes still show at the next launch's scan.
        *self.watcher.lock().expect("watcher lock") = watcher.ok();
        self.rewatch();
    }

    /// Watches exactly the current library folders: after one is added or
    /// removed, or a drive comes back (LIB-6).
    pub fn rewatch(&self) {
        let roots = self.index.read().expect("index lock").roots().to_vec();
        if let Some(watcher) = self.watcher.lock().expect("watcher lock").as_mut() {
            watcher.watch(&roots);
        }
    }

    /// Brings the index up to date with folders the watcher reported, then
    /// saves it, queues new thumbnails, and tells the UI (LIB-4).
    fn changed<R: Runtime>(&self, app: &AppHandle<R>, folders: &[PathBuf]) {
        let mut edit_files_changed = Vec::new();
        let mut arrived = Vec::new();
        {
            let _scanning = self.scanning.lock().expect("scan lock");
            let roots = self.index.read().expect("index lock").roots().to_vec();
            let mut orphans = Vec::new();
            for folder in folders {
                if let Some(root) = roots.iter().find(|root| folder.starts_with(root)) {
                    let report = Index::scan_shared(&self.index, root, folder);
                    orphans.extend(report.orphan_edit_files);
                    edit_files_changed.extend(report.edit_files_changed);
                    arrived.extend(report.new_photos);
                }
            }
            let renamed = self.reattach_renamed(&orphans);
            arrived.retain(|id| !renamed.contains(id));
            self.reconcile_marks();
        }
        self.save();
        self.queue_all(app);
        let _ = LibraryChanged.emit(app);
        self.photos_arrived(app, &arrived);
        // The photo open in the Editor may be one of them (FIL-3).
        if !edit_files_changed.is_empty()
            && let Some(editor) = app.try_state::<crate::editor::Editor>()
        {
            editor.changed_outside(app, &edit_files_changed);
        }
    }

    /// Moves the cache to `cache`: the workers stop and start again there.
    /// Thumbnails already made stay where they were; they're rebuilt as
    /// needed (SET-1, when the default place is synced).
    pub fn move_cache<R: Runtime>(&self, app: &AppHandle<R>, cache: &Path) {
        let new = Store::open(app, cache);
        let old = std::mem::replace(&mut *self.store.write().expect("store lock"), new);
        // Dropping the old workers waits for them to stop. That happens after
        // the lock is released: a worker finishing a job reads the store to
        // report progress, and would otherwise wait for this forever.
        drop(old);
        self.forget_progress();
        self.start_watching(app);
    }

    /// Where the cache is now.
    pub fn cache(&self) -> PathBuf {
        self.store.read().expect("store lock").cache.clone()
    }

    /// Clears the cache in place (SET-2): the workers stop, `clear` runs
    /// with none of them writing, and new ones start in the same place.
    pub fn restart_cache<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        cache: &Path,
        clear: impl FnOnce(),
    ) {
        let new = Store::open(app, cache);
        let old = std::mem::replace(&mut *self.store.write().expect("store lock"), new);
        // As in move_cache: the old workers stop once the lock is released.
        drop(old);
        self.forget_progress();
        clear();
    }

    /// Removes the edit files a scope covers (CLN-2, CLN-4), then saves the
    /// index and tells the UI. Clean up isn't undone with Ctrl+Z, since the
    /// files can be put back from the Recycle Bin or Trash; the changes
    /// before it aren't either, as they were to files now gone. When only
    /// orphans went, no photo changed, so those still are (BRW-11).
    pub fn clean_up<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        scope: &CleanupScope,
        trash_all: &dyn Fn(&[PathBuf]) -> std::io::Result<()>,
    ) -> CleanupReport {
        let report = {
            // One write at a time, as with the Library's changes.
            let mut history = self.history.lock().expect("history lock");
            let report = Index::clean_up(&self.index, scope, trash_all);
            if report.photos > 0 {
                *history = History::default();
                crate::menu::history_changed(app, None, None);
            }
            report
        };
        if report.photos > 0 {
            self.save();
            // Edited photos' thumbnails show them unedited again.
            self.queue_all(app);
            let _ = LibraryChanged.emit(app);
        }
        report
    }

    /// Forgets the whole library, for a full reset (CLN-2): no folders, no
    /// marks, nothing to undo or paste, and the cache back in its default
    /// place, where nothing is written yet. `trash` first moves Seura's own
    /// files to the Trash, while nothing here can write them again; if it
    /// fails, nothing is forgotten.
    pub fn forget<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        seura: &Path,
        trash: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.downloads.stop();
        let _scanning = self.scanning.lock().expect("scan lock");
        let mut history = self.history.lock().expect("history lock");
        trash()?;
        *self.watcher.lock().expect("watcher lock") = None;
        self.empty_into(Store::open(app, &crate::locations::default_cache(seura)));
        self.ready.lock().expect("ready lock").clear();
        *self.marks.lock().expect("marks lock") = Marks::load(seura);
        *self.new_photos.lock().expect("new photos lock") = NewPhotos::default();
        *self.copied.lock().expect("copied lock") = None;
        *self.unsaved_details.lock().expect("unsaved lock") = None;
        *history = History::default();
        crate::menu::history_changed(app, None, None);
        drop(history);
        drop(_scanning);
        // For the folders the Welcome screen adds.
        self.start_watching(app);
        Ok(())
    }

    /// Empties the index and puts `new` in the old store's place, as one step
    /// under the index's lock. Thumbnails are queued under it too (see
    /// [`Library::queue`]), so photos of the old library only ever reach the
    /// old workers, which have stopped when this returns: nothing writes a
    /// thumbnail of theirs afterwards, in the old cache or the new.
    fn empty_into(&self, new: Store) {
        let old = {
            let mut index = self.index.write().expect("index lock");
            let old = std::mem::replace(&mut *self.store.write().expect("store lock"), new);
            *index = Index::with_roots(Vec::new());
            old
        };
        // As in move_cache, once the locks are released: a worker finishing
        // a job takes both.
        drop(old);
        self.forget_progress();
    }

    /// Forgets the thumbnails counted for workers that have stopped, so
    /// their unfinished jobs don't hold the progress bar back. The caller
    /// queues the library again for the new workers.
    fn forget_progress(&self) {
        self.progress.lock().expect("progress lock").total = 0;
    }

    /// Queues thumbnails for the photos `photos` picks. The index stays
    /// locked until the workers have them, so a full reset can't come in
    /// between and leave its new workers with photos of the old library.
    fn queue(
        &self,
        photos: impl FnOnce(&Index) -> Vec<PhotoId>,
        add: impl FnOnce(&ThumbnailWorkers, Vec<seura_library::Job>) -> usize,
    ) {
        let index = self.index.read().expect("index lock");
        let jobs = photos(&index)
            .into_iter()
            .filter_map(|id| index.thumbnail_job(id))
            .collect();
        let added = add(&self.store.read().expect("store lock").workers, jobs);
        self.progress.lock().expect("progress lock").total += added;
    }

    /// The photos now on screen: their thumbnails are made first (LIB-3).
    pub fn show(&self, ids: Vec<PhotoId>) {
        self.queue(|_| ids, ThumbnailWorkers::show);
    }

    /// Queues thumbnails for every photo in the library, behind whatever is
    /// on screen, so the whole library is ready to browse (LIB-3, PRF-3).
    /// Thumbnails already in the cache are skipped almost at once.
    pub fn queue_all<R: Runtime>(&self, app: &AppHandle<R>) {
        self.queue(
            |index| index.photo_ids().collect(),
            ThumbnailWorkers::queue_background,
        );
        self.send_progress(app, true);
    }

    /// How far the pass has got right now, unthrottled: for the measurement
    /// script, which mustn't depend on an event it may have missed.
    pub fn progress_now(&self) -> ScanProgress {
        let pending = self.store.read().expect("store lock").workers.pending();
        let progress = self.progress.lock().expect("progress lock");
        if pending == 0 && progress.scanning.is_none() {
            return ScanProgress::default();
        }
        ScanProgress {
            scanning: progress.scanning.clone(),
            done: progress.total.saturating_sub(pending) as u32,
            total: progress.total as u32,
        }
    }

    /// Says how far the pass has got, at most every 250 ms unless `now`.
    fn send_progress<R: Runtime>(&self, app: &AppHandle<R>, now: bool) {
        let pending = self.store.read().expect("store lock").workers.pending();
        let mut progress = self.progress.lock().expect("progress lock");
        let due = progress
            .last_sent
            .is_none_or(|sent| sent.elapsed() >= PROGRESS_INTERVAL);
        let finished = pending == 0 && progress.scanning.is_none();
        if !(now || due || finished) {
            return;
        }
        let event = if finished {
            progress.total = 0;
            ScanProgress {
                scanning: None,
                ..ScanProgress::default()
            }
        } else {
            ScanProgress {
                scanning: progress.scanning.clone(),
                done: progress.total.saturating_sub(pending) as u32,
                total: progress.total as u32,
            }
        };
        progress.last_sent = Some(Instant::now());
        drop(progress);
        let _ = event.emit(app);
    }

    /// Tells the UI about the thumbnails finished since last time, if any,
    /// and saves what decoding learned when it's due. Called every
    /// [`THUMBNAILS_INTERVAL`].
    pub fn send_thumbnails<R: Runtime>(&self, app: &AppHandle<R>) {
        let ready = std::mem::take(&mut *self.ready.lock().expect("ready lock"));
        if !ready.is_empty() {
            let _ = ThumbnailsReady(ready).emit(app);
        }
        self.save_details_when_due();
    }

    /// Saves the index if decoding learned something new and the thumbnails
    /// are done, or it has waited [`SAVE_DETAILS_EVERY`].
    fn save_details_when_due(&self) {
        let since = *self.unsaved_details.lock().expect("unsaved lock");
        let Some(since) = since else {
            return;
        };
        let idle = self.store.read().expect("store lock").workers.pending() == 0;
        if idle || since.elapsed() >= SAVE_DETAILS_EVERY {
            *self.unsaved_details.lock().expect("unsaved lock") = None;
            self.save();
        }
    }

    /// Removes thumbnails from the cache, for photos no longer in the
    /// library. The cache is Seura's own and rebuilt from the photos, so
    /// they're deleted, not sent to the Trash; only files in the cache.
    pub fn drop_thumbnails(&self, keys: &[String]) {
        let store = self.store.read().expect("store lock");
        for key in keys {
            let _ = std::fs::remove_file(store.thumbnails.path(key));
        }
    }

    /// Deletes thumbnails no photo in the library uses any more, such as
    /// those of photos deleted or folders renamed while the app was closed,
    /// once they've been unused for a week. Photos on a disconnected drive
    /// are still in the library, so theirs are kept (LIB-6).
    pub fn sweep_thumbnails(&self) {
        let keep: HashSet<String> = {
            let index = self.index.read().expect("index lock");
            index
                .photo_ids()
                .filter_map(|id| index.thumbnail_job(id))
                .flat_map(|job| {
                    // The cloud service's image, while it may be shown.
                    let system = job
                        .placeholder
                        .then(|| ThumbnailCache::system_key(&job.key));
                    [Some(job.key), system].into_iter().flatten()
                })
                .collect()
        };
        let thumbnails = self.store.read().expect("store lock").thumbnails.clone();
        thumbnails.sweep(&keep, SWEEP_AFTER);
    }

    /// Which library folders' drives are connected now (LIB-6).
    pub fn availability(&self) -> Vec<bool> {
        let roots = self.index.read().expect("index lock").roots().to_vec();
        roots.iter().map(|root| root.is_dir()).collect()
    }

    /// Where the thumbnail to show is, or would be.
    pub fn thumbnail_path(&self, key: &str) -> PathBuf {
        self.store
            .read()
            .expect("store lock")
            .thumbnails
            .shown_path(key)
    }

    /// Waits for additions to stop, then offers them (REV-1).
    fn photos_arrived<R: Runtime>(&self, app: &AppHandle<R>, ids: &[PhotoId]) {
        let start = self
            .new_photos
            .lock()
            .expect("new photos lock")
            .arrived(ids, Instant::now());
        if !start {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let library = app.state::<Library>();
            loop {
                match library.settle_new_photos(NEW_PHOTOS_QUIET) {
                    Settled::Wait(wait) => std::thread::sleep(wait),
                    Settled::Done { changed } => {
                        if changed {
                            let _ = LibraryChanged.emit(&app);
                        }
                        return;
                    }
                }
            }
        });
    }

    fn settle_new_photos(&self, quiet: Duration) -> Settled {
        let index = self.index.read().expect("index lock");
        self.new_photos
            .lock()
            .expect("new photos lock")
            .settle(Instant::now(), quiet, |id| index.path(id))
    }

    /// The first scan after launch: what it finds that the snapshot didn't
    /// have is new, and offered at once (REV-1).
    pub fn launch_scan<R: Runtime>(&self, app: &AppHandle<R>) {
        let found = self.scan_all(app);
        if self.compare_launch {
            self.new_photos
                .lock()
                .expect("new photos lock")
                .arrived(&found, Instant::now());
            self.settle_new_photos(Duration::ZERO);
        }
    }

    /// Rescans every library folder, saves the snapshot, and queues the
    /// thumbnails. Runs on a background thread; the grid shows the snapshot
    /// meanwhile, and the status bar says how far it's got (LIB-3). Nothing
    /// it finds is offered as new: a folder just added doesn't count.
    pub fn rescan<R: Runtime>(&self, app: &AppHandle<R>) {
        self.scan_all(app);
    }

    /// The scan, returning the photos it found for the first time.
    fn scan_all<R: Runtime>(&self, app: &AppHandle<R>) -> Vec<PhotoId> {
        let mut found = Vec::new();
        let scanning = self.scanning.lock().expect("scan lock");
        let roots = self.index.read().expect("index lock").roots().to_vec();
        for root in roots {
            let name = root.file_name().map_or_else(
                || root.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            self.progress.lock().expect("progress lock").scanning = Some(name);
            self.send_progress(app, true);
            let report = Index::scan_shared(&self.index, &root, &root);
            let renamed = self.reattach_renamed(&report.orphan_edit_files);
            found.extend(
                report
                    .new_photos
                    .into_iter()
                    .filter(|id| !renamed.contains(id)),
            );
        }
        self.reconcile_marks();
        drop(scanning);
        self.progress.lock().expect("progress lock").scanning = None;
        self.save();
        self.queue_all(app);
        found
    }

    /// The photos marked for deletion that are in the index (REV-4).
    pub fn marked(&self, index: &Index) -> HashSet<PhotoId> {
        self.marks.lock().expect("marks lock").ids(index)
    }

    /// Marks photos for deletion, or unmarks them (REV-4). Nothing moves.
    pub fn set_marked(&self, ids: &[PhotoId], marked: bool) -> std::io::Result<()> {
        let index = self.index.read().expect("index lock");
        self.marks
            .lock()
            .expect("marks lock")
            .set(&index, ids, marked)
    }

    /// Takes the marks off those of these photos that have one, as one action
    /// to undo (REV-6, BRW-11), and returns how many did. Marking and
    /// unmarking in a review aren't in the history: X is its own undo there.
    pub fn unmark<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        ids: &[PhotoId],
    ) -> std::io::Result<usize> {
        let mut history = self.history.lock().expect("history lock");
        let marked: Vec<PhotoId> = {
            let index = self.index.read().expect("index lock");
            let mut marks = self.marks.lock().expect("marks lock");
            let current = marks.ids(&index);
            let marked: Vec<PhotoId> = ids
                .iter()
                .copied()
                .filter(|id| current.contains(id))
                .collect();
            marks.set(&index, &marked, false)?;
            marked
        };
        let count = marked.len();
        history.record(Action::unmarked(marked));
        crate::menu::history_changed(app, history.next_undo(), history.next_redo());
        Ok(count)
    }

    /// Marks photos again (undoing an unmark) or unmarks them (redoing it),
    /// and returns those still in the library.
    fn restore_marks(&self, ids: &[PhotoId], marked: bool) -> Vec<PhotoId> {
        let index = self.index.read().expect("index lock");
        let present: Vec<PhotoId> = ids
            .iter()
            .copied()
            .filter(|id| index.photo(*id).is_some())
            .collect();
        match self
            .marks
            .lock()
            .expect("marks lock")
            .set(&index, &present, marked)
        {
            Ok(()) => present,
            Err(_) => Vec::new(),
        }
    }

    /// Brings the marks up to date once a scan has finished: the index holds
    /// every photo only then. A failed save keeps the marks as they were.
    fn reconcile_marks(&self) {
        let index = self.index.read().expect("index lock");
        let _ = self.marks.lock().expect("marks lock").reconcile(&index);
    }

    /// Lets go of marks on photos just deleted, unless a scan is running,
    /// which will do it when it finishes.
    pub fn settle_marks(&self) {
        if let Ok(_scanning) = self.scanning.try_lock() {
            self.reconcile_marks();
        }
    }

    /// Gives renamed photos their edit files back (FIL-6).
    /// Returns the photos that got their edit file back: renamed, not new.
    fn reattach_renamed(&self, orphans: &[PathBuf]) -> Vec<PhotoId> {
        if orphans.is_empty() {
            return Vec::new();
        }
        Index::reattach_renamed(
            &self.index,
            orphans,
            crate::editor::WRITER,
            time::OffsetDateTime::now_utc(),
        )
    }

    /// Saves the index in the cache; not one of a library with no folders,
    /// so the Welcome screen writes nothing (SET-1).
    pub fn save(&self) {
        let index = self.index.read().expect("index lock");
        let cache = self.store.read().expect("store lock").cache.clone();
        if index.worth_saving(&cache) {
            // A failed snapshot only costs a full scan next launch.
            let _ = index.save_snapshot(&cache);
        }
    }

    /// Queues thumbnails for these photos behind whatever is on screen.
    pub fn queue_photos(&self, ids: Vec<PhotoId>) {
        self.queue(|_| ids, ThumbnailWorkers::queue_background);
    }

    /// Queues thumbnails for a folder's photos behind whatever is on screen.
    pub fn queue_folder(&self, folder: FolderId) {
        self.queue(
            |index| index.query(Scope::Folder(folder), &Filter::default()),
            ThumbnailWorkers::queue_background,
        );
    }
}

/// Called on a worker thread when a thumbnail job ends.
fn finished<R: Runtime>(app: &AppHandle<R>, id: PhotoId, outcome: Outcome) {
    let Some(library) = app.try_state::<Library>() else {
        return;
    };
    if let Outcome::Ready(Some(made)) = &outcome {
        let new = library
            .index
            .write()
            .expect("index lock")
            .record_details(id, made);
        if new {
            library
                .unsaved_details
                .lock()
                .expect("unsaved lock")
                .get_or_insert_with(Instant::now);
        }
    }
    library.send_progress(app, false);
    library
        .ready
        .lock()
        .expect("ready lock")
        .push(ThumbnailReady {
            id: id.value(),
            cloud_only: outcome == Outcome::CloudOnly,
            needs_codec: outcome == Outcome::NeedsCodec,
            failed: matches!(outcome, Outcome::Failed(_)),
        });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    /// The grid asks for thumbnails at any moment, also during a full reset.
    /// Photos of the library that's going must never reach the new workers,
    /// which would write them in the cache the reset has just removed.
    #[test]
    fn a_reset_gives_the_new_workers_no_photo_of_the_old_library_cln_2() {
        let home = tempfile::tempdir().unwrap();
        let photos = home.path().join("Photos");
        std::fs::create_dir(&photos).unwrap();
        for n in 0..20 {
            // Enough of a JPEG for the scan. The workers can't decode it, but
            // report it all the same.
            std::fs::write(photos.join(format!("{n}.jpg")), [0xFF, 0xD8, 0xFF, 0xE1]).unwrap();
        }
        for _ in 0..50 {
            let index = RwLock::new(Index::with_roots(vec![photos.clone()]));
            Index::scan_shared(&index, &photos, &photos);
            let index = index.into_inner().unwrap();
            let ids: Vec<PhotoId> = index.photo_ids().collect();
            assert_eq!(ids.len(), 20);
            let old = Store::start(&home.path().join("old"), |_, _| {});
            let library = Library::with(index, old, false, home.path());

            let reached = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&reached);
            let new = Store::start(&home.path().join("new"), move |_, _| {
                counted.fetch_add(1, Ordering::SeqCst);
            });
            let stop = AtomicBool::new(false);
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    scope.spawn(|| {
                        while !stop.load(Ordering::SeqCst) {
                            library.show(ids.clone());
                        }
                    });
                }
                std::thread::sleep(Duration::from_millis(2));
                library.empty_into(new);
                std::thread::sleep(Duration::from_millis(2));
                stop.store(true, Ordering::SeqCst);
            });
            // Waits for the new workers, so every job they had is counted.
            drop(library);
            assert_eq!(reached.load(Ordering::SeqCst), 0);
        }
    }
}
