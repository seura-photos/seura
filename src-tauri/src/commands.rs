//! Commands the UI can call. Each one is also listed in `build.rs`, which
//! generates the permission the UI's capability grants for it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use seura_library::{
    AddFolder, Change, EditFileState, Filter, FolderId, PhotoId, Problem, SIDEBAR_WIDTHS, Scope,
    Sort, SortBy, THUMBNAIL_SIZES, is_cloud_only, is_placeholder,
};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::cleanup::{CleanupChoices, CleanupDone, CleanupSummary, CleanupWhere};
use crate::editor::{ChangeDetail, EditSteps, Editor};
use crate::exporting::{ExportChoices, ExportReport, ExportStart, Exporting};
use crate::library::{AppSettings, CopiedResult, EnhanceReport, Library, LibraryChanged};
use crate::presets::{PresetOutcome, PresetProblem, PresetSummary, Presets};
use crate::updates::UpdateStatus;
use crate::viewer::{Viewer, Wanted};
use crate::welcome;
use seura_edit::{Amount, CoreOperation, Strength, Vignette, WhiteBalance};

/// The app's version, from `Cargo.toml`.
#[tauri::command]
#[specta::specta]
pub fn app_version() -> String {
    crate::about::VERSION.to_string()
}

/// Opens one of About's links in the default browser (SET-5).
#[tauri::command]
#[specta::specta]
pub fn open_link(link: crate::about::Link) -> Result<(), String> {
    tauri_plugin_opener::open_url(link.url(), None::<&str>).map_err(|error| error.to_string())
}

/// Opens the third-party notices bundled with the app in the system's
/// default text viewer (SET-5).
#[tauri::command]
#[specta::specta]
pub fn open_notices(app: AppHandle) -> Result<(), String> {
    let path = crate::about::notices(&app)?;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|error| error.to_string())
}

/// A folder with photos directly in it.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    /// The folder, for showing its photos; `None` for a library folder that
    /// has no photos yet, or whose drive has never been scanned.
    pub id: Option<u32>,
    /// For library folders: which one, for removing it (LIB-5).
    pub root: Option<u32>,
    /// For subfolders: the folder above.
    pub parent: Option<u32>,
    pub path: String,
    pub name: String,
    /// Photos directly in the folder, the ones the grid shows (BRW-1).
    pub photos: u32,
    /// Photos in the folder and everything below it.
    pub total: u32,
    /// False when its drive isn't connected (LIB-6).
    pub available: bool,
}

/// A photo, as the grid needs it.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoInfo {
    pub id: u32,
    pub name: String,
    /// Upright dimensions, once the photo has been decoded.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Only in the cloud: never downloaded for browsing (LIB-9).
    pub cloud_only: bool,
    /// When it was taken, in seconds since 1970 on the camera's own clock,
    /// if known (raw values: the UI formats them, ACC-6).
    pub taken: Option<f64>,
    /// The file's modification time, in seconds since 1970.
    pub modified: f64,
    /// 0 to 5 stars, from its edit file.
    pub rating: u8,
    /// Its edit file holds edits.
    pub edited: bool,
    /// Its edit file exists but can't be read (FIL-4).
    pub unreadable: bool,
    /// Marked for deletion in a review (REV-4).
    pub marked: bool,
}

/// The grid's order and size (BRW-2, BRW-3), from the settings.
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ViewSettings {
    /// `dateTaken`, `fileName`, or `dateModified`.
    pub sort_by: String,
    pub ascending: bool,
    /// Grid cell size in logical pixels, 96 to 256.
    pub thumbnail_size: u32,
    /// The sidebar's width in logical pixels, once the user has chosen one
    /// (#74); otherwise it follows the window.
    pub sidebar_width: Option<u32>,
}

fn sort_name(by: SortBy) -> &'static str {
    match by {
        SortBy::DateTaken => "dateTaken",
        SortBy::FileName => "fileName",
        SortBy::DateModified => "dateModified",
    }
}

#[tauri::command]
#[specta::specta]
pub fn view_settings(settings: State<'_, AppSettings>) -> ViewSettings {
    let settings = &settings.0.lock().expect("settings lock").settings;
    ViewSettings {
        sort_by: sort_name(settings.sort.by).into(),
        ascending: settings.sort.ascending,
        thumbnail_size: settings.thumbnail_size,
        sidebar_width: settings.sidebar_width,
    }
}

/// Sets the grid's order for the whole app, and remembers it (BRW-2).
#[tauri::command]
#[specta::specta]
pub fn set_sort(
    settings: State<'_, AppSettings>,
    by: String,
    ascending: bool,
) -> Result<(), String> {
    let by = match by.as_str() {
        "dateTaken" => SortBy::DateTaken,
        "fileName" => SortBy::FileName,
        "dateModified" => SortBy::DateModified,
        other => return Err(format!("no such order: {other}")),
    };
    let mut settings = settings.0.lock().expect("settings lock");
    settings.settings.sort = Sort { by, ascending };
    settings.save().map_err(|error| error.to_string())
}

/// Sets the grid's cell size, and remembers it (BRW-3).
#[tauri::command]
#[specta::specta]
pub fn set_thumbnail_size(settings: State<'_, AppSettings>, size: u32) -> Result<(), String> {
    let mut settings = settings.0.lock().expect("settings lock");
    settings.settings.thumbnail_size = size.clamp(THUMBNAIL_SIZES.0, THUMBNAIL_SIZES.1);
    settings.save().map_err(|error| error.to_string())
}

/// Sets the sidebar's width, and remembers it; none goes back to the
/// default, which follows the window (#74).
#[tauri::command]
#[specta::specta]
pub fn set_sidebar_width(
    settings: State<'_, AppSettings>,
    width: Option<u32>,
) -> Result<(), String> {
    let mut settings = settings.0.lock().expect("settings lock");
    settings.settings.sidebar_width =
        width.map(|width| width.clamp(SIDEBAR_WIDTHS.0, SIDEBAR_WIDTHS.1));
    settings.save().map_err(|error| error.to_string())
}

/// What adding a folder did (LIB-1).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AddFolderResult {
    /// The user closed the folder dialog.
    Cancelled,
    Added,
    /// Already in the library, itself or inside this library folder.
    AlreadyIncluded {
        folder: String,
    },
    /// Added, replacing these library folders inside it.
    Absorbed {
        folders: Vec<String>,
    },
}

/// Asks for a folder with the system's dialog (ACC-4), adds it to the
/// library, and scans it. The UI never sees a path it could open itself
/// (decision 0009).
#[tauri::command]
#[specta::specta]
pub async fn add_folder(app: AppHandle) -> Result<AddFolderResult, String> {
    let Some(path) = pick_folder(&app).await? else {
        return Ok(AddFolderResult::Cancelled);
    };

    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        let added = library
            .index
            .write()
            .expect("index lock")
            .add_root(&path)
            .map_err(|error| error.to_string())?;
        let result = match added {
            AddFolder::AlreadyIncluded(folder) => {
                return Ok(AddFolderResult::AlreadyIncluded {
                    folder: display(&folder),
                });
            }
            AddFolder::Added => AddFolderResult::Added,
            AddFolder::Absorbed(folders) => AddFolderResult::Absorbed {
                folders: folders.iter().map(|folder| display(folder)).collect(),
            },
        };
        // The settings file holds the library folders (SET-3).
        let roots = library.index.read().expect("index lock").roots().to_vec();
        let settings = app.state::<AppSettings>();
        let mut settings = settings.0.lock().expect("settings lock");
        settings.settings.library_folders = roots;
        settings.save().map_err(|error| error.to_string())?;
        drop(settings);
        library.rewatch();
        library.rescan(&app);
        let _ = LibraryChanged.emit(&app);
        Ok(result)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The folders that have photos directly in them, by path.
///
/// This and the other quick commands that read the index run off the main
/// thread (`async`): the main thread also delivers events to the UI, and a
/// command waiting there waits behind them.
#[tauri::command(async)]
#[specta::specta]
pub fn folders(library: State<'_, Library>) -> Vec<FolderInfo> {
    let index = library.index.read().expect("index lock");
    let available: Vec<(PathBuf, bool)> = index
        .roots()
        .iter()
        .map(|root| (root.clone(), root.is_dir()))
        .collect();
    index
        .folder_tree()
        .into_iter()
        .map(|entry| FolderInfo {
            id: entry.id.map(|id| id.value()),
            root: entry.root.map(|position| position as u32),
            parent: entry.parent.map(|id| id.value()),
            name: entry.path.file_name().map_or_else(
                || display(&entry.path),
                |name| name.to_string_lossy().into_owned(),
            ),
            path: display(&entry.path),
            photos: entry.photos as u32,
            total: entry.total as u32,
            // A subfolder is available when its library folder is.
            available: available
                .iter()
                .find(|(root, _)| entry.path.starts_with(root))
                .is_none_or(|(_, available)| *available),
        })
        .collect()
}

/// Removes a library folder from the library (LIB-5), by its position among
/// the library folders: nothing on disk is touched, its edit files stay,
/// and its thumbnails leave the cache.
#[tauri::command]
#[specta::specta]
pub async fn remove_folder(app: AppHandle, root: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        let (keys, roots) = {
            let mut index = library.index.write().expect("index lock");
            let path = index
                .roots()
                .get(root as usize)
                .cloned()
                .ok_or("that folder isn't in the library")?;
            let keys = index.remove_root(&path);
            (keys, index.roots().to_vec())
        };
        library.drop_thumbnails(&keys);
        library.rewatch();
        let settings = app.state::<AppSettings>();
        let mut settings = settings.0.lock().expect("settings lock");
        settings.settings.library_folders = roots;
        settings.save().map_err(|error| error.to_string())?;
        drop(settings);
        library.save();
        let _ = LibraryChanged.emit(&app);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What the grid is narrowed to (FND-1), applied to whatever it shows.
#[derive(Clone, Debug, Default, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoFilter {
    /// 0 for any rating.
    pub min_rating: u8,
    /// A photo must have all of these, exactly.
    pub tags: Vec<String>,
    pub edited: Option<bool>,
    /// Inclusive bounds on the date taken, in seconds since 1970 on the
    /// camera's own clock. Either one alone leaves that side open.
    pub taken_from: Option<f64>,
    pub taken_to: Option<f64>,
}

impl PhotoFilter {
    /// The index's filter, or None when nothing can match: a tag no photo
    /// has any more.
    fn resolve(&self, index: &seura_library::Index) -> Option<Filter> {
        let tags = self
            .tags
            .iter()
            .map(|tag| index.tag_id(tag))
            .collect::<Option<Vec<_>>>()?;
        let taken = (self.taken_from.is_some() || self.taken_to.is_some()).then(|| {
            (
                self.taken_from.map_or(i64::MIN, |seconds| seconds as i64),
                self.taken_to.map_or(i64::MAX, |seconds| seconds as i64),
            )
        });
        Some(Filter {
            min_rating: self.min_rating,
            tags,
            edited: self.edited,
            taken,
        })
    }
}

/// A folder's own photos (BRW-1), in the app's order (BRW-2). Their
/// thumbnails are queued behind the visible ones.
#[tauri::command(async)]
#[specta::specta]
pub fn photos(
    library: State<'_, Library>,
    settings: State<'_, AppSettings>,
    folder: u32,
    filter: PhotoFilter,
) -> Vec<PhotoInfo> {
    let sort = settings.0.lock().expect("settings lock").settings.sort;
    let folder = FolderId::new(folder);
    let photos = {
        let index = library.index.read().expect("index lock");
        let ids = filter.resolve(&index).map_or_else(Vec::new, |filter| {
            index.query(Scope::Folder(folder), &filter)
        });
        photo_infos(&library, &index, index.sorted(ids, sort))
    };
    library.queue_folder(folder);
    photos
}

/// The photos with exactly this tag, from every folder (TAG-5), in the
/// app's order (BRW-2). Their thumbnails are queued behind the visible ones.
#[tauri::command(async)]
#[specta::specta]
pub fn tag_photos(
    library: State<'_, Library>,
    settings: State<'_, AppSettings>,
    tag: String,
    filter: PhotoFilter,
) -> Vec<PhotoInfo> {
    let sort = settings.0.lock().expect("settings lock").settings.sort;
    let index = library.index.read().expect("index lock");
    let (Some(id), Some(filter)) = (index.tag_id(&tag), filter.resolve(&index)) else {
        return Vec::new();
    };
    let ids = index.sorted(index.query(Scope::Tag(id), &filter), sort);
    let photos = photo_infos(&library, &index, ids.clone());
    drop(index);
    library.queue_photos(ids);
    photos
}

/// Photos anywhere in the library whose file name or a tag contains the
/// text, ignoring case and Unicode form (FND-2, TAG-2), in the app's order.
/// Unlike a folder or tag, it doesn't queue their thumbnails: each letter
/// typed would queue every result again, flooding the UI with thumbnails
/// already made (M3 slice 11). Every scan queues the whole library, and the
/// grid asks for the ones on screen.
#[tauri::command(async)]
#[specta::specta]
pub fn search_photos(
    library: State<'_, Library>,
    settings: State<'_, AppSettings>,
    text: String,
    filter: PhotoFilter,
) -> Vec<PhotoInfo> {
    let sort = settings.0.lock().expect("settings lock").settings.sort;
    let index = library.index.read().expect("index lock");
    let Some(filter) = filter.resolve(&index) else {
        return Vec::new();
    };
    let ids = index.sorted(index.search(&text, &filter), sort);
    photo_infos(&library, &index, ids)
}

/// The photos of a review's batch that are still in the library, in the
/// order given (REV-2). The grid's list won't do: a rating or a tag can take
/// a photo out of what the grid shows.
#[tauri::command(async)]
#[specta::specta]
pub fn review_photos(library: State<'_, Library>, ids: Vec<u32>) -> Vec<PhotoInfo> {
    let index = library.index.read().expect("index lock");
    photo_infos(
        &library,
        &index,
        ids.into_iter().map(PhotoId::new).collect(),
    )
}

/// What the new-photos banner says (REV-1).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NewPhotosInfo {
    pub count: u32,
    /// The folder with the most of them.
    pub folder: String,
    pub other_folders: u32,
}

/// The photos the banner offers, once additions have settled; `None` when
/// there are none, or none are left.
#[tauri::command(async)]
#[specta::specta]
pub fn new_photos(library: State<'_, Library>) -> Option<NewPhotosInfo> {
    let index = library.index.read().expect("index lock");
    let new_photos = library.new_photos.lock().expect("new photos lock");
    let mut by_folder: std::collections::HashMap<_, u32> = std::collections::HashMap::new();
    for photo in new_photos.shown().iter().filter_map(|id| index.photo(*id)) {
        *by_folder.entry(photo.folder).or_default() += 1;
    }
    let count = by_folder.values().sum();
    // By name too, so that a tie comes out the same every time.
    let folder = by_folder
        .iter()
        .filter_map(|(folder, photos)| {
            let name = index.folder(*folder)?.path.file_name()?;
            Some((*photos, name.to_string_lossy().into_owned()))
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)))?
        .1;
    Some(NewPhotosInfo {
        count,
        folder,
        other_folders: by_folder.len() as u32 - 1,
    })
}

/// Not now, or a review that has started: they're no longer offered (REV-1).
#[tauri::command(async)]
#[specta::specta]
pub fn dismiss_new_photos(library: State<'_, Library>) {
    library
        .new_photos
        .lock()
        .expect("new photos lock")
        .dismiss();
}

/// The banner's photos for a review, oldest first (question 7).
#[tauri::command(async)]
#[specta::specta]
pub fn new_photos_review(library: State<'_, Library>) -> Vec<PhotoInfo> {
    let ids = library
        .new_photos
        .lock()
        .expect("new photos lock")
        .shown()
        .to_vec();
    let index = library.index.read().expect("index lock");
    let mut photos = photo_infos(&library, &index, ids);
    let when = |photo: &PhotoInfo| photo.taken.unwrap_or(photo.modified);
    photos.sort_by(|a, b| when(a).total_cmp(&when(b)));
    photos
}

/// How much of a review's batch is in the cloud, for its one question (REV-2).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCloud {
    pub cloud_only: u32,
    /// In bytes.
    pub cloud_size: f64,
}

/// What's in the cloud among the photos a review is about to show.
#[tauri::command(async)]
#[specta::specta]
pub fn review_cloud(app: AppHandle, ids: Vec<u32>) -> ReviewCloud {
    let library = app.state::<Library>();
    for id in &ids {
        library.downloaded(&app, PhotoId::new(*id));
    }
    let index = library.index.read().expect("index lock");
    let mut cloud = ReviewCloud::default();
    for photo in ids
        .into_iter()
        .filter_map(|id| index.photo(PhotoId::new(id)))
        .filter(|photo| photo.placeholder)
    {
        cloud.cloud_only += 1;
        cloud.cloud_size += photo.size as f64;
    }
    cloud
}

/// Fetches these photos ahead of a review, replacing the list before: an
/// empty list stops fetching (REV-2, LIB-9).
#[tauri::command(async)]
#[specta::specta]
pub fn download_ahead(app: AppHandle, ids: Vec<u32>) {
    app.state::<Library>().download_ahead(&app, ids);
}

/// Downloads marked photos in the cloud, after the user has confirmed moving
/// them to the Recycle Bin or Trash (REV-4, BRW-9). [`stop_downloads`] ends
/// it early, and what hasn't arrived stays as it is.
#[tauri::command]
#[specta::specta]
pub async fn download_photos(app: AppHandle, ids: Vec<u32>) -> Result<EnhanceReport, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        app.state::<Library>().download_photos(&app, &ids)
    })
    .await
    .map_err(|error| error.to_string())
}

/// How many of a review's photos it changed (REV-5).
#[derive(Clone, Debug, Default, Serialize, Type)]
pub struct ReviewCounts {
    pub rated: u32,
    pub edited: u32,
    pub tagged: u32,
}

/// What was done to these photos since a review began, in seconds since 1970,
/// from their edit files' histories (REV-5). A change that was undone isn't
/// counted, and Editor changes are, as any other.
#[tauri::command(async)]
#[specta::specta]
pub fn review_counts(library: State<'_, Library>, ids: Vec<u32>, since: f64) -> ReviewCounts {
    let mut counts = ReviewCounts::default();
    // Histories are in whole seconds.
    let Ok(since) = time::OffsetDateTime::from_unix_timestamp(since.floor() as i64) else {
        return counts;
    };
    for path in photo_paths(&library, &ids) {
        let Ok(Some(file)) = seura_edit::EditFile::load(&seura_edit::edit_file_path(&path)) else {
            continue;
        };
        let changed = file.document.changed_since(since);
        counts.rated += u32::from(changed.rating);
        counts.edited += u32::from(changed.look);
        counts.tagged += u32::from(changed.tags);
    }
    counts
}

/// Marks photos for deletion, or unmarks them (REV-4). Nothing moves until
/// the review's one confirmation.
#[tauri::command(async)]
#[specta::specta]
pub fn set_marked(app: AppHandle, ids: Vec<u32>, marked: bool) -> Result<(), String> {
    let library = app.state::<Library>();
    let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
    library
        .set_marked(&ids, marked)
        .map_err(|error| error.to_string())?;
    let _ = LibraryChanged.emit(&app);
    Ok(())
}

/// Takes the marks off those of these photos that have one (REV-6), and says
/// how many did: one action to undo. In the Library and Viewer, X only ever
/// unmarks.
#[tauri::command(async)]
#[specta::specta]
pub fn unmark_photos(app: AppHandle, ids: Vec<u32>) -> Result<u32, String> {
    let library = app.state::<Library>();
    let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
    let count = library
        .unmark(&app, &ids)
        .map_err(|error| error.to_string())?;
    if count > 0 {
        let _ = LibraryChanged.emit(&app);
    }
    Ok(count as u32)
}

/// Photos as the grid needs them.
fn photo_infos(
    library: &Library,
    index: &seura_library::Index,
    ids: Vec<PhotoId>,
) -> Vec<PhotoInfo> {
    let marked = library.marked(index);
    ids.into_iter()
        .filter_map(|id| {
            let photo = index.photo(id)?;
            Some(PhotoInfo {
                id: id.value(),
                name: photo.name.to_string(),
                width: photo.dimensions.map(|(width, _)| width),
                height: photo.dimensions.map(|(_, height)| height),
                cloud_only: photo.placeholder,
                taken: photo.taken.map(|seconds| seconds as f64),
                modified: photo.modified.secs as f64,
                rating: photo.rating,
                edited: photo.edit_file == EditFileState::Read { edited: true },
                unreadable: photo.edit_file == EditFileState::Unreadable,
                marked: marked.contains(&id),
            })
        })
        .collect()
}

/// One node of the TAGS tree (TAG-5).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagInfo {
    /// The full tag, `family/kids`, which selects it.
    pub tag: String,
    /// The last level, `kids`, as the tree shows it.
    pub name: String,
    /// The node above, for nested tags.
    pub parent: Option<String>,
    /// Photos with exactly this tag; none for a node no photo has exactly,
    /// which shows no count (TAG-5).
    pub photos: Option<u32>,
}

/// The TAGS tree: every tag some photo has, and the nodes above each.
#[tauri::command(async)]
#[specta::specta]
pub fn tags(library: State<'_, Library>) -> Vec<TagInfo> {
    let index = library.index.read().expect("index lock");
    index
        .tag_tree()
        .into_iter()
        .map(|entry| TagInfo {
            tag: entry.tag,
            name: entry.name,
            parent: entry.parent,
            photos: entry.photos.map(|count| count as u32),
        })
        .collect()
}

/// One photo's details for the Info panel (BRW-6).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDetails {
    pub id: u32,
    pub name: String,
    /// The folder, from its library folder down: `["Pictures", "2026", "Summer"]`.
    pub folder: Vec<String>,
    /// In bytes.
    pub size: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// As in `PhotoInfo`.
    pub taken: Option<f64>,
    pub rating: u8,
    pub tags: Vec<String>,
    pub edited: bool,
    pub unreadable: bool,
    /// Enhance is applied (REV-2): in its history and not undone.
    pub enhanced: bool,
    /// Marked for deletion in a review (REV-4).
    pub marked: bool,
    /// In a read-only folder: it can't be tagged or rated (TAG-7).
    pub read_only: bool,
    /// Only in the cloud: its metadata isn't read, which would download it
    /// (LIB-9), so the camera, lens, and location are unknown.
    pub cloud_only: bool,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// In millimeters.
    pub focal_length: Option<f64>,
    /// The 35 mm equivalent, where the photo records it.
    pub focal_length_35mm: Option<f64>,
    pub f_number: Option<f64>,
    /// Shutter speed in seconds, ISO, and exposure compensation in stops.
    pub exposure_time: Option<f64>,
    pub iso: Option<u32>,
    pub exposure_bias: Option<f64>,
    /// The file's modification time, in seconds since 1970: shown when
    /// there's no date taken.
    pub modified: f64,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// A photo's details for the Info panel (BRW-6): what the index knows, and
/// the camera, lens, and location from its EXIF, read now (decision 0012).
#[tauri::command]
#[specta::specta]
pub async fn photo_details(app: AppHandle, id: u32) -> Result<PhotoDetails, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mut details, path) = {
            let library = app.state::<Library>();
            let index = library.index.read().expect("index lock");
            let photo = index
                .photo(PhotoId::new(id))
                .ok_or("that photo isn't in the library")?;
            let path = index
                .path(PhotoId::new(id))
                .ok_or("that photo isn't in the library")?;
            let root = index.roots().iter().find(|root| path.starts_with(root));
            let folder = path
                .parent()
                .map(|parent| folder_names(root.map(PathBuf::as_path), parent))
                .unwrap_or_default();
            let details = PhotoDetails {
                id,
                name: photo.name.to_string(),
                folder,
                size: photo.size as f64,
                width: photo.dimensions.map(|(width, _)| width),
                height: photo.dimensions.map(|(_, height)| height),
                taken: photo.taken.map(|seconds| seconds as f64),
                rating: photo.rating,
                tags: photo
                    .tags
                    .iter()
                    .filter_map(|tag| index.tag(*tag).map(str::to_string))
                    .collect(),
                edited: photo.edit_file == EditFileState::Read { edited: true },
                unreadable: photo.edit_file == EditFileState::Unreadable,
                enhanced: photo.edit_file == EditFileState::Read { edited: true }
                    && seura_edit::EditFile::load(&seura_edit::edit_file_path(&path))
                        .ok()
                        .flatten()
                        .is_some_and(|file| file.document.has_applied(Change::Enhance.label())),
                marked: library.marked(&index).contains(&PhotoId::new(id)),
                read_only: index
                    .folder(photo.folder)
                    .is_some_and(|folder| folder.read_only),
                cloud_only: std::fs::metadata(&path).map_or(photo.placeholder, |metadata| {
                    is_cloud_only(&path, &metadata)
                }),
                camera: None,
                lens: None,
                focal_length: None,
                focal_length_35mm: None,
                f_number: None,
                exposure_time: None,
                iso: None,
                exposure_bias: None,
                modified: photo.modified.secs as f64,
                latitude: None,
                longitude: None,
            };
            (details, path)
        };
        if !details.cloud_only {
            let exif = seura_image::details(&path);
            details.taken = details.taken.or(exif.taken.map(|seconds| seconds as f64));
            details.camera = exif.camera;
            details.lens = exif.lens;
            details.focal_length = exif.focal_length;
            details.focal_length_35mm = exif.focal_length_35mm;
            details.f_number = exif.f_number;
            details.exposure_time = exif.exposure_time;
            details.iso = exif.iso;
            details.exposure_bias = exif.exposure_bias;
            details.latitude = exif.latitude;
            details.longitude = exif.longitude;
        }
        Ok(details)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A folder's names from its library folder down, or just its own name
/// outside one.
fn folder_names(root: Option<&Path>, folder: &Path) -> Vec<String> {
    let name = |path: &Path| {
        path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    match root.and_then(|root| Some((root, folder.strip_prefix(root).ok()?))) {
        Some((root, below)) => std::iter::once(name(root))
            .chain(
                below
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned()),
            )
            .collect(),
        None => vec![name(folder)],
    }
}

/// What several selected photos share, for the Info panel (BRW-6). From the
/// index alone: nothing is read.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SelectionSummary {
    pub count: u32,
    /// Their sizes added up, in bytes.
    pub size: f64,
    /// The earliest and latest date taken among those that have one.
    pub first_taken: Option<f64>,
    pub last_taken: Option<f64>,
    /// Their rating, if they all have the same one.
    pub rating: Option<u8>,
    /// Tags every one of them has.
    pub tags: Vec<String>,
    /// Tags only some of them have, with how many (TAG-8).
    pub partial_tags: Vec<TagCount>,
    /// How many are in read-only folders (TAG-7).
    pub read_only: u32,
    /// How many are marked for deletion (REV-4).
    pub marked: u32,
}

/// A tag and a number of photos.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub tag: String,
    pub count: u32,
}

/// How many of `photos` have each of their tags, in natural order.
fn tag_counts(index: &seura_library::Index, photos: &[&seura_library::Photo]) -> Vec<TagCount> {
    let mut counts: Vec<(seura_library::TagId, u32)> = Vec::new();
    for photo in photos {
        for tag in &photo.tags {
            match counts.iter_mut().find(|(id, _)| id == tag) {
                Some((_, count)) => *count += 1,
                None => counts.push((*tag, 1)),
            }
        }
    }
    let mut counts: Vec<TagCount> = counts
        .into_iter()
        .filter_map(|(id, count)| {
            Some(TagCount {
                tag: index.tag(id)?.to_string(),
                count,
            })
        })
        .collect();
    counts.sort_by(|a, b| seura_library::natural(&a.tag, &b.tag));
    counts
}

#[tauri::command(async)]
#[specta::specta]
pub fn selection_summary(library: State<'_, Library>, ids: Vec<u32>) -> SelectionSummary {
    let index = library.index.read().expect("index lock");
    let marked = library.marked(&index);
    let photos: Vec<_> = ids
        .iter()
        .filter_map(|id| index.photo(PhotoId::new(*id)))
        .collect();
    let Some(first) = photos.first() else {
        return SelectionSummary::default();
    };
    let taken = photos.iter().filter_map(|photo| photo.taken);
    let rating = first.rating;
    SelectionSummary {
        count: photos.len() as u32,
        size: photos.iter().map(|photo| photo.size as f64).sum(),
        first_taken: taken.clone().min().map(|seconds| seconds as f64),
        last_taken: taken.max().map(|seconds| seconds as f64),
        rating: photos
            .iter()
            .all(|photo| photo.rating == rating)
            .then_some(rating),
        tags: first
            .tags
            .iter()
            .filter(|tag| photos.iter().all(|photo| photo.tags.contains(tag)))
            .filter_map(|tag| index.tag(*tag).map(str::to_string))
            .collect(),
        partial_tags: tag_counts(&index, &photos)
            .into_iter()
            .filter(|tag| (tag.count as usize) < photos.len())
            .collect(),
        read_only: photos
            .iter()
            .filter(|photo| {
                index
                    .folder(photo.folder)
                    .is_some_and(|folder| folder.read_only)
            })
            .count() as u32,
        marked: ids
            .iter()
            .filter(|id| marked.contains(&PhotoId::new(**id)))
            .count() as u32,
    }
}

/// A change to photos' tags or rating (TAG-3, TAG-4, TAG-6).
#[derive(Clone, Debug, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PhotoChange {
    /// 0 to 5 stars; 0 clears the rating.
    Rating {
        stars: u8,
    },
    AddTag {
        tag: String,
    },
    RemoveTag {
        tag: String,
    },
    /// A quarter turn (BRW-10, EDT-4).
    Rotate {
        clockwise: bool,
    },
    /// One-click enhance (BRW-10, EDT-12).
    Enhance,
}

/// What a change did, in numbers of photos.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChangeResult {
    /// Their edit files were written, created, or moved to the Trash.
    pub changed: u32,
    /// In a read-only folder (TAG-7).
    pub read_only: u32,
    /// Their edit file can't be read, so it's left alone (FIL-4).
    pub unreadable: u32,
    /// Couldn't be changed for another reason, such as a full drive.
    pub failed: u32,
    /// Only in the cloud, so not enhanced: the user chose not to download
    /// them (BRW-10).
    pub cloud_only: u32,
}

/// Changes the tags or rating of photos in the library, writing their edit
/// files beside them (FIL-1, FIL-2). Photos already as asked are left alone.
#[tauri::command]
#[specta::specta]
pub async fn change_photos(
    app: AppHandle,
    ids: Vec<u32>,
    change: PhotoChange,
) -> Result<ChangeResult, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        let change = match change {
            PhotoChange::Rating { stars } => Change::Rating(stars.min(5)),
            PhotoChange::AddTag { tag } => Change::AddTag(tag),
            PhotoChange::RemoveTag { tag } => Change::RemoveTag(tag),
            PhotoChange::Rotate { clockwise } => Change::Rotate { clockwise },
            PhotoChange::Enhance => Change::Enhance,
        };
        let report = app.state::<Library>().change(&app, &ids, &change);
        let mut result = ChangeResult {
            changed: report.changed.len() as u32,
            ..ChangeResult::default()
        };
        for (_, problem) in &report.problems {
            match problem {
                Problem::ReadOnly => result.read_only += 1,
                Problem::Unreadable => result.unreadable += 1,
                Problem::CloudOnly => result.cloud_only += 1,
                _ => result.failed += 1,
            }
        }
        result
    })
    .await
    .map_err(|error| error.to_string())
}

/// What Enhance would involve, for the UI to ask first when a selection
/// includes photos in the cloud (BRW-10, LIB-9).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Enhancing {
    /// In the cloud, so enhancing them downloads them.
    pub cloud_only: u32,
    /// Their total size, in bytes.
    pub cloud_size: f64,
    /// On this computer, so enhancing them downloads nothing.
    pub on_computer: u32,
}

/// Asks each photo's file, which only reads its attributes, whether it's in
/// the cloud; the index and grid follow if it has changed. Photos in
/// read-only folders count as neither: Enhance can't change them.
#[tauri::command(async)]
#[specta::specta]
pub fn enhancing(app: AppHandle, ids: Vec<u32>) -> Enhancing {
    let library = app.state::<Library>();
    for id in &ids {
        library.downloaded(&app, PhotoId::new(*id));
    }
    let index = library.index.read().expect("index lock");
    let mut enhancing = Enhancing::default();
    for id in ids {
        let Some(photo) = index.photo(PhotoId::new(id)) else {
            continue;
        };
        if index
            .folder(photo.folder)
            .is_some_and(|folder| folder.read_only)
        {
            continue;
        }
        if photo.placeholder {
            enhancing.cloud_only += 1;
            enhancing.cloud_size += photo.size as f64;
        } else {
            enhancing.on_computer += 1;
        }
    }
    enhancing
}

/// Enhances photos, downloading those in the cloud (BRW-10, LIB-9). It takes
/// as long as the downloads do; [`stop_downloads`] ends it early.
#[tauri::command]
#[specta::specta]
pub async fn enhance_downloading(app: AppHandle, ids: Vec<u32>) -> Result<EnhanceReport, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        app.state::<Library>().enhance_downloading(&app, &ids)
    })
    .await
    .map_err(|error| error.to_string())
}

/// Stops Enhance's downloads: nothing more is downloaded, and the photo in
/// progress isn't waited for. Photos already enhanced stay so (BRW-10).
#[tauri::command]
#[specta::specta]
pub fn stop_downloads(library: State<'_, Library>) {
    library.stop_downloads();
}

/// Which groups to paste (PRE-1).
#[derive(Clone, Copy, Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PasteChoices {
    pub adjustments: bool,
    pub effects: bool,
    pub geometry: bool,
}

impl From<PasteChoices> for seura_edit::PasteGroups {
    fn from(choices: PasteChoices) -> seura_edit::PasteGroups {
        seura_edit::PasteGroups {
            adjustments: choices.adjustments,
            effects: choices.effects,
            geometry: choices.geometry,
        }
    }
}

/// What's held to paste, for the dialog (PRE-1): the photo it came from, and
/// whether there's anything in each group.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopiedSummary {
    pub name: String,
    pub adjustments: bool,
    pub effects: bool,
    pub geometry: bool,
}

/// What a paste did, in numbers of photos (PRE-1).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PasteResult {
    /// Their edit files were written, created, or moved to the Trash.
    pub changed: u32,
    /// In a read-only folder (TAG-7).
    pub read_only: u32,
    /// Their edit file can't be read, so it's left alone (FIL-4).
    pub unreadable: u32,
    /// Couldn't be changed for another reason, such as a full drive.
    pub failed: u32,
    /// Their shape was needed and isn't known, since they're only in the
    /// cloud, so their crop and rotation weren't changed (LIB-9).
    pub kept_geometry: u32,
}

/// Copies a photo's edits, for pasting (PRE-1). The copy stays in memory in
/// the core, and a photo with no edits leaves the last copy as it was.
#[tauri::command]
#[specta::specta]
pub async fn copy_edits(app: AppHandle, id: u32) -> Result<CopiedResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Library>().copy_edits(PhotoId::new(id))
    })
    .await
    .map_err(|error| error.to_string())
}

/// What's held to paste, if anything (PRE-1).
#[tauri::command]
#[specta::specta]
pub fn copied_edits(library: State<'_, Library>) -> Option<CopiedSummary> {
    library.copied().map(|copied| CopiedSummary {
        adjustments: copied.edits.holds(seura_edit::Stage::Tone),
        effects: copied.edits.holds(seura_edit::Stage::Effects),
        geometry: copied.edits.holds(seura_edit::Stage::Geometry),
        name: copied.name,
    })
}

/// Pastes what's held onto photos, as one action to undo (PRE-1, PRE-2;
/// BRW-11). Each chosen group replaces the photo's.
#[tauri::command]
#[specta::specta]
pub async fn paste_edits(
    app: AppHandle,
    ids: Vec<u32>,
    choices: PasteChoices,
) -> Result<PasteResult, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        let (report, kept_geometry) = app
            .state::<Library>()
            .paste(&app, &ids, choices.into())
            .ok_or("nothing is copied")?;
        Ok::<_, String>(paste_result(&report, kept_geometry))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A paste's report, in numbers of photos.
fn paste_result(report: &seura_library::ChangeReport, kept_geometry: u32) -> PasteResult {
    let mut result = PasteResult {
        changed: report.changed.len() as u32,
        kept_geometry,
        ..PasteResult::default()
    };
    for (_, problem) in &report.problems {
        match problem {
            Problem::ReadOnly => result.read_only += 1,
            Problem::Unreadable => result.unreadable += 1,
            _ => result.failed += 1,
        }
    }
    result
}

/// What applying a preset did (PRE-4).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PresetApplied {
    /// Applied, in numbers of photos, as a paste reports it.
    Applied { result: PasteResult },
    /// The preset couldn't be applied; nothing changed.
    Problem { problem: PresetProblem },
}

/// Applies a preset to photos from the Library, as one action to undo
/// (PRE-4; BRW-11). The stages it holds replace the photos' and the others
/// stay; nothing is downloaded (LIB-9).
#[tauri::command]
#[specta::specta]
pub async fn apply_preset(
    app: AppHandle,
    ids: Vec<u32>,
    name: String,
) -> Result<PresetApplied, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let (copied, groups) = match app.state::<Presets>().load(&name) {
            Ok(loaded) => loaded,
            Err(problem) => return PresetApplied::Problem { problem },
        };
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        let (report, kept_geometry) = app
            .state::<Library>()
            .apply_preset(&app, &ids, &name, &copied, groups);
        PresetApplied::Applied {
            result: paste_result(&report, kept_geometry),
        }
    })
    .await
    .map_err(|error| error.to_string())
}

/// The open photo's settings with a preset applied, for the Editor to show
/// while the preset is hovered or focused (PRE-4). Nothing is written.
/// `None` if the preset can't be applied, or the photo isn't open.
#[tauri::command]
#[specta::specta]
pub async fn preset_preview(
    app: AppHandle,
    id: u32,
    name: String,
) -> Result<Option<RenderSettings>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (copied, groups) = app.state::<Presets>().load(&name).ok()?;
        app.state::<Editor>()
            .preset_preview(id, &copied, groups)
            .map(RenderSettings::from)
    })
    .await
    .map_err(|error| error.to_string())
}

/// The presets in the Presets folder, by name (PRE-5).
#[tauri::command]
#[specta::specta]
pub async fn presets(app: AppHandle) -> Result<Vec<PresetSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let presets = app.state::<Presets>();
        presets.watch(&app);
        crate::presets::summaries(&presets.folder).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What a photo's edits could save as a preset, for its dialog (PRE-3):
/// whether there's anything in each group. `None` if there's nothing to
/// save, or its edit file can't be read.
#[tauri::command]
#[specta::specta]
pub async fn preset_source(app: AppHandle, id: u32) -> Result<Option<CopiedSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (name, edits) = app.state::<Library>().edits_of(PhotoId::new(id)).ok()?;
        let edits = edits?;
        Some(CopiedSummary {
            adjustments: edits.holds(seura_edit::Stage::Tone),
            effects: edits.holds(seura_edit::Stage::Effects),
            geometry: edits.holds(seura_edit::Stage::Geometry),
            name,
        })
    })
    .await
    .map_err(|error| error.to_string())
}

/// Saves a photo's edits in the chosen groups as a preset named `name`
/// (PRE-3), atomically. A name in use is replaced only with `replace`,
/// which the user is asked for first.
#[tauri::command]
#[specta::specta]
pub async fn save_preset(
    app: AppHandle,
    id: u32,
    name: String,
    choices: PasteChoices,
    replace: bool,
) -> Result<PresetOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let edits = match app.state::<Library>().edits_of(PhotoId::new(id)) {
            Ok((_, Some(edits))) => edits,
            Ok((_, None)) => return Ok(PresetOutcome::NothingToSave),
            Err(CopiedResult::Unreadable { .. }) => return Ok(PresetOutcome::Unreadable),
            Err(_) => return Ok(PresetOutcome::Gone),
        };
        let Some(clean) = seura_edit::clean_preset_name(&name) else {
            return Ok(PresetOutcome::InvalidName);
        };
        let Some(preset) = edits.preset(&clean, choices.into()) else {
            return Ok(PresetOutcome::NothingToSave);
        };
        let presets = app.state::<Presets>();
        let saved = presets.folder.save(
            &clean,
            preset,
            replace,
            crate::editor::WRITER,
            time::OffsetDateTime::now_utc(),
        );
        // The first preset makes the folder.
        presets.watch(&app);
        match saved {
            Ok(name) => {
                crate::presets::changed(&app);
                Ok(PresetOutcome::Done { name })
            }
            Err(error) => crate::presets::outcome(error),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Renames a preset (PRE-5). Another preset's name is refused, so nothing
/// is replaced.
#[tauri::command]
#[specta::specta]
pub async fn rename_preset(
    app: AppHandle,
    from: String,
    to: String,
) -> Result<PresetOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let renamed = app.state::<Presets>().folder.rename(
            &from,
            &to,
            crate::editor::WRITER,
            time::OffsetDateTime::now_utc(),
        );
        match renamed {
            Ok(name) => {
                crate::presets::changed(&app);
                Ok(PresetOutcome::Done { name })
            }
            Err(error) => crate::presets::outcome(error),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Moves a preset to the Recycle Bin or Trash, once confirmed (PRE-5;
/// CLAUDE.md rule 5).
#[tauri::command]
#[specta::specta]
pub async fn delete_preset(app: AppHandle, name: String) -> Result<PresetOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        match app
            .state::<Presets>()
            .folder
            .remove(&name, seura_library::move_to_trash)
        {
            Ok(()) => {
                crate::presets::changed(&app);
                Ok(PresetOutcome::Done { name })
            }
            Err(error) => crate::presets::outcome(error),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What the notice bar says about one photo's files (FIL-5, FIL-7).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoNotices {
    /// Edits in its edit file Seura can't show, from a newer version or
    /// another app; they're kept when it's changed (FIL-5).
    pub not_shown: u32,
    /// Another program changed the photo since its edits were made, so they
    /// may not line up (FIL-7).
    pub original_changed: bool,
}

/// Checks one photo's files for the notice bar. Fingerprinting a photo the
/// first time reads all of it, so it runs off the UI's thread.
#[tauri::command]
#[specta::specta]
pub async fn photo_notices(app: AppHandle, id: u32) -> Result<PhotoNotices, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let notices =
            seura_library::Index::file_notices(&app.state::<Library>().index, PhotoId::new(id));
        PhotoNotices {
            not_shown: notices.not_shown as u32,
            original_changed: notices.original_changed,
        }
    })
    .await
    .map_err(|error| error.to_string())
}

/// What Start over did (FIL-4).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StartOverResult {
    /// The names the old edit files are kept under, in `Unreadable edit
    /// files` in Seura's folder.
    pub kept: Vec<String>,
    /// Their edit file can be read now, so it was left as it is.
    pub readable: u32,
    /// In a read-only folder (TAG-7).
    pub read_only: u32,
    /// Couldn't be started over for another reason.
    pub failed: u32,
}

/// Starts photos over from edit files that can't be read, once the user
/// has confirmed with Start over (FIL-4): each old file is kept, unchanged,
/// in `Unreadable edit files` in Seura's folder, named with the time in the
/// user's time zone, `utc_offset_minutes` ahead of UTC.
#[tauri::command]
#[specta::specta]
pub async fn start_over(
    app: AppHandle,
    ids: Vec<u32>,
    utc_offset_minutes: i32,
) -> Result<StartOverResult, String> {
    let kept_in = crate::locations::seura_folder(&app)
        .map_err(|error| error.to_string())?
        .join(seura_library::UNREADABLE_FOLDER);
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let offset = time::UtcOffset::from_whole_seconds(utc_offset_minutes.saturating_mul(60))
            .unwrap_or(time::UtcOffset::UTC);
        let at = time::OffsetDateTime::now_utc().to_offset(offset);
        let library = app.state::<Library>();
        let mut result = StartOverResult::default();
        for id in ids {
            match seura_library::Index::start_over(
                &library.index,
                PhotoId::new(id),
                &kept_in,
                at,
                &seura_library::move_to_trash,
            ) {
                Ok(seura_library::StartedOver::Kept(path)) => result.kept.push(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
                Ok(seura_library::StartedOver::Readable | seura_library::StartedOver::Missing) => {
                    result.readable += 1
                }
                Err(Problem::ReadOnly) => result.read_only += 1,
                Err(_) => result.failed += 1,
            }
        }
        library.save();
        let _ = LibraryChanged.emit(&app);
        result
    })
    .await
    .map_err(|error| error.to_string())
}

/// Shows kept edit files in Explorer or Finder (FIL-4): only files, by
/// name, in `Unreadable edit files` in Seura's folder, never another path.
#[tauri::command]
#[specta::specta]
pub async fn show_kept_files(app: AppHandle, names: Vec<String>) -> Result<(), String> {
    let kept_in = crate::locations::seura_folder(&app)
        .map_err(|error| error.to_string())?
        .join(seura_library::UNREADABLE_FOLDER);
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = names
            .iter()
            .filter(|name| Path::new(name).file_name() == Some(std::ffi::OsStr::new(name)))
            .map(|name| kept_in.join(name))
            .filter(|path| path.is_file())
            .collect();
        if paths.is_empty() {
            return tauri_plugin_opener::open_path(&kept_in, None::<&str>)
                .map_err(|error| error.to_string());
        }
        tauri_plugin_opener::reveal_items_in_dir(&paths).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What the tag picker offers for photos, filtered by what's typed (TAG-3,
/// TAG-8). Matching ignores case and Unicode form (TAG-2).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagChoices {
    /// Tags all of them have: shown as chips, each with ×.
    pub on_all: Vec<String>,
    /// Tags only some of them have, with how many: listed first, so Enter
    /// adds one to the rest (TAG-8).
    pub on_some: Vec<TagCount>,
    /// The library's other tags that contain the text, with how many photos
    /// have each (TAG-3, TAG-5).
    pub others: Vec<TagCount>,
    /// The text, cleaned up, is already a tag in the library, so there's
    /// nothing to create.
    pub exists: bool,
}

#[tauri::command(async)]
#[specta::specta]
pub fn tag_choices(library: State<'_, Library>, ids: Vec<u32>, text: String) -> TagChoices {
    choose_tags(&library.index.read().expect("index lock"), &ids, text)
}

fn choose_tags(index: &seura_library::Index, ids: &[u32], text: String) -> TagChoices {
    let photos: Vec<_> = ids
        .iter()
        .filter_map(|id| index.photo(PhotoId::new(*id)))
        .collect();
    let typed = seura_edit::clean_tags(&[text]).pop().unwrap_or_default();
    let key = seura_edit::tag_key(&typed);
    let wanted = |tag: &str| seura_edit::tag_key(tag).contains(&key);
    let (on_all, on_some): (Vec<_>, Vec<_>) = tag_counts(index, &photos)
        .into_iter()
        .partition(|tag| tag.count as usize == photos.len());
    let mut others: Vec<TagCount> = index
        .tags()
        .filter(|(_, tag, _)| {
            wanted(tag)
                && !on_all
                    .iter()
                    .chain(&on_some)
                    .any(|chosen| chosen.tag == *tag)
        })
        .map(|(_, tag, count)| TagCount {
            tag: tag.to_string(),
            count: count as u32,
        })
        .collect();
    others.sort_by(|a, b| seura_library::natural(&a.tag, &b.tag));
    TagChoices {
        exists: !typed.is_empty() && index.matching_tag(&typed).is_some(),
        on_all: on_all.into_iter().map(|tag| tag.tag).collect(),
        on_some: on_some.into_iter().filter(|tag| wanted(&tag.tag)).collect(),
        others,
    }
}

/// What undo or redo did (BRW-11), for the notice that says so.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStep {
    /// `rating`, `addTag`, `removeTag`, `rotateLeft`, `rotateRight`,
    /// `enhance`, `paste`, `preset`, or `unmark`.
    pub kind: String,
    /// The tag added or removed.
    pub tag: Option<String>,
    /// Photos undone or redone.
    pub done: u32,
    /// Photos left alone: changed since, or failing the edit format's
    /// consistency check.
    pub skipped: u32,
}

impl From<seura_library::UndoReport> for HistoryStep {
    fn from(report: seura_library::UndoReport) -> HistoryStep {
        let (kind, tag) = match report.change {
            Change::Rating(_) => ("rating", None),
            Change::AddTag(tag) => ("addTag", Some(tag)),
            Change::RemoveTag(tag) => ("removeTag", Some(tag)),
            Change::Rotate { clockwise: true } => ("rotateRight", None),
            Change::Rotate { clockwise: false } => ("rotateLeft", None),
            Change::Enhance => ("enhance", None),
            Change::Paste => ("paste", None),
            Change::Preset(name) => ("preset", Some(name)),
            Change::Unmark => ("unmark", None),
        };
        HistoryStep {
            kind: kind.into(),
            tag,
            done: report.done as u32,
            skipped: report.skipped as u32,
        }
    }
}

/// Undoes the Library's last action, whatever is selected now (BRW-11).
/// `None` when there's nothing to undo.
#[tauri::command]
#[specta::specta]
pub async fn undo(app: AppHandle) -> Result<Option<HistoryStep>, String> {
    let _under_way = crate::updates::batch_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Library>().undo(&app).map(HistoryStep::from)
    })
    .await
    .map_err(|error| error.to_string())
}

/// Redoes the last action undone (BRW-11).
#[tauri::command]
#[specta::specta]
pub async fn redo(app: AppHandle) -> Result<Option<HistoryStep>, String> {
    let _under_way = crate::updates::batch_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Library>().redo(&app).map(HistoryStep::from)
    })
    .await
    .map_err(|error| error.to_string())
}

/// The files of photos in the index, never any other path.
fn photo_paths(library: &Library, ids: &[u32]) -> Vec<PathBuf> {
    let index = library.index.read().expect("index lock");
    ids.iter()
        .filter_map(|id| index.path(PhotoId::new(*id)))
        .collect()
}

/// Whether any photo is chosen (selected, or shown in the Viewer), so the
/// macOS menu bar's photo commands can be turned on or off (BRW-8).
#[tauri::command]
#[specta::specta]
pub fn photos_chosen(app: AppHandle, chosen: bool) {
    crate::menu::photos_chosen(&app, chosen);
}

/// Shows photos in Explorer or Finder, selected there (BRW-8). Only their
/// attributes are read, so a cloud-only photo isn't downloaded (LIB-9).
#[tauri::command]
#[specta::specta]
pub async fn show_in_folder(app: AppHandle, ids: Vec<u32>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = photo_paths(&app.state::<Library>(), &ids);
        if paths.is_empty() {
            return Err("those photos aren't in the library".to_string());
        }
        tauri_plugin_opener::reveal_items_in_dir(&paths).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What opening photos in the default app would involve, for the UI to
/// confirm first when it's many or some are in the cloud (BRW-8, LIB-9).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    pub count: u32,
    /// How many are cloud-only, asked of the files' attributes: opening
    /// them downloads them.
    pub cloud_only: u32,
}

#[tauri::command(async)]
#[specta::specta]
pub fn opening(library: State<'_, Library>, ids: Vec<u32>) -> Opening {
    let paths = photo_paths(&library, &ids);
    let cloud_only = paths
        .iter()
        .filter(|path| std::fs::metadata(path).is_ok_and(|metadata| is_cloud_only(path, &metadata)))
        .count();
    Opening {
        count: paths.len() as u32,
        cloud_only: cloud_only as u32,
    }
}

/// What deleting photos would involve, for the confirmation to say (BRW-9).
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Deleting {
    /// Photos that would go to the Recycle Bin or Trash.
    pub count: u32,
    /// Of those, how many have an edit file, which goes too: restoring a
    /// photo's edits means restoring that file as well.
    pub edit_files: u32,
    /// Of those, how many are in a folder a sync service keeps, and the
    /// service: deleting them removes them from the cloud and the user's
    /// other devices too.
    pub synced: u32,
    pub service: Option<String>,
    /// Left as they are: in a read-only folder (TAG-7).
    pub read_only: u32,
    /// Left as they are: only in the cloud, so they can't go to the Recycle
    /// Bin or Trash (journal, `2026-10-26-trash-measurements.md`).
    pub cloud_only: u32,
    /// Their total size in bytes and their service, for a review to say what
    /// downloading them involves (REV-4).
    pub cloud_size: f64,
    pub cloud_service: Option<String>,
    /// Left as they are: on a drive with no Recycle Bin, such as a USB stick
    /// or a network share.
    pub no_trash: u32,
    /// Left as they are, by id: on the Mac, in a file provider's folder
    /// such as OneDrive's, where macOS refuses to move them to the Trash for
    /// Seura (#112), and the service, for the confirmation to name.
    pub file_provider: Vec<u32>,
    pub file_provider_service: Option<String>,
}

#[tauri::command(async)]
#[specta::specta]
pub fn deleting(library: State<'_, Library>, ids: Vec<u32>) -> Deleting {
    let photos: Vec<(u32, PathBuf, bool)> = {
        let index = library.index.read().expect("index lock");
        ids.iter()
            .filter_map(|id| {
                let photo = PhotoId::new(*id);
                let read_only = index
                    .folder(index.photo(photo)?.folder)
                    .is_some_and(|folder| folder.read_only);
                Some((*id, index.path(photo)?, read_only))
            })
            .collect()
    };
    let mut deleting = Deleting::default();
    // Asked once per folder: a selection is often one folder's photos.
    let mut services: std::collections::HashMap<PathBuf, Option<String>> =
        std::collections::HashMap::new();
    let mut trash_for: std::collections::HashMap<PathBuf, bool> = std::collections::HashMap::new();
    for (id, path, read_only) in photos {
        let folder = path.parent().unwrap_or(&path).to_path_buf();
        if read_only {
            deleting.read_only += 1;
        } else if !*trash_for
            .entry(folder.clone())
            .or_insert_with_key(|folder| seura_library::has_trash(folder))
        {
            deleting.no_trash += 1;
        } else if seura_library::trash_refused(&path) {
            deleting.file_provider.push(id);
            if deleting.file_provider_service.is_none() {
                deleting.file_provider_service = crate::synced::sync_service(&folder);
            }
        } else if let Some(metadata) = std::fs::metadata(&path).ok().filter(is_placeholder) {
            deleting.cloud_only += 1;
            deleting.cloud_size += metadata.len() as f64;
            if deleting.cloud_service.is_none() {
                deleting.cloud_service = services
                    .entry(folder.clone())
                    .or_insert_with(|| crate::synced::sync_service(&folder))
                    .clone();
            }
        } else {
            deleting.count += 1;
            if std::fs::symlink_metadata(seura_edit::edit_file_path(&path)).is_ok() {
                deleting.edit_files += 1;
            }
            let service = services
                .entry(folder.clone())
                .or_insert_with(|| crate::synced::sync_service(&folder));
            if let Some(service) = service {
                deleting.synced += 1;
                deleting.service.get_or_insert_with(|| service.clone());
            }
        }
    }
    deleting
}

/// What deleting did (BRW-9), in numbers of photos.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    /// Moved to the Recycle Bin or Trash, with their edit files.
    pub deleted: u32,
    pub read_only: u32,
    pub cloud_only: u32,
    pub no_trash: u32,
    /// On the Mac, in a file provider's folder (#112).
    pub file_provider: u32,
    /// The system didn't move them, such as files in use.
    pub failed: u32,
    /// Why, in the system's own words, for the first of them (#112).
    pub failed_reason: Option<String>,
}

/// Moves photos and their edit files to the Recycle Bin or Trash, once the
/// user has confirmed (BRW-9; CLAUDE.md rule 5). Never deleted for good.
#[tauri::command]
#[specta::specta]
pub async fn delete_photos(app: AppHandle, ids: Vec<u32>) -> Result<DeleteResult, String> {
    let _under_way = (ids.len() > 1).then(|| crate::updates::batch_under_way(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        let report = seura_library::Index::delete_photos(
            &library.index,
            &ids,
            &seura_library::move_all_to_trash,
        );
        let mut result = DeleteResult {
            deleted: report.deleted.len() as u32,
            ..DeleteResult::default()
        };
        for (_, problem) in &report.problems {
            match problem {
                seura_library::DeleteProblem::ReadOnly => result.read_only += 1,
                seura_library::DeleteProblem::CloudOnly => result.cloud_only += 1,
                seura_library::DeleteProblem::NoTrash => result.no_trash += 1,
                seura_library::DeleteProblem::FileProvider => result.file_provider += 1,
                seura_library::DeleteProblem::Gone => {}
                seura_library::DeleteProblem::Failed(reason) => {
                    result.failed += 1;
                    if !reason.is_empty() {
                        result.failed_reason.get_or_insert_with(|| reason.clone());
                    }
                }
            }
        }
        if !report.deleted.is_empty() {
            library.settle_marks();
            library.save();
            let _ = LibraryChanged.emit(&app);
        }
        result
    })
    .await
    .map_err(|error| error.to_string())
}

/// Opens photos in the system's default app for them (BRW-8). That app
/// reads them, so it downloads a cloud-only one: the user asked for it, and
/// the UI confirms first when it's several (LIB-9).
#[tauri::command]
#[specta::specta]
pub async fn open_in_default_app(app: AppHandle, ids: Vec<u32>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = photo_paths(&app.state::<Library>(), &ids);
        if paths.is_empty() {
            return Err("those photos aren't in the library".to_string());
        }
        for path in paths {
            tauri_plugin_opener::open_path(&path, None::<&str>)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The photos now on screen, in order: their thumbnails are made first (LIB-3).
#[tauri::command(async)]
#[specta::specta]
pub fn show_thumbnails(library: State<'_, Library>, ids: Vec<u32>) {
    library.show(ids.into_iter().map(PhotoId::new).collect());
}

/// A photo's edits as the preview renders them: every core operation's
/// parameters (seura-render's `Settings`), neutral where the edit file has
/// none. The preview writes them into the shaders' uniform block.
#[derive(Clone, Debug, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RenderSettings {
    pub rotate: u16,
    pub flip_h: bool,
    pub flip_v: bool,
    pub straighten: f32,
    pub crop_x: f64,
    pub crop_y: f64,
    pub crop_width: f64,
    pub crop_height: f64,
    pub exposure_ev: f32,
    pub temperature: f32,
    pub tint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub black_and_white: f32,
    pub sepia: f32,
    pub vignette_amount: f32,
    pub vignette_size: f32,
    /// `seura.redEye`'s circles (EDT-7).
    pub red_eye: Vec<RedEyeCircle>,
}

/// One of `seura.redEye`'s circles: x and y as fractions of the upright
/// photo, the radius as a fraction of its shorter side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct RedEyeCircle {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl From<seura_render::Settings> for RenderSettings {
    fn from(settings: seura_render::Settings) -> RenderSettings {
        let seura_render::Settings {
            rotate,
            flip_h,
            flip_v,
            straighten,
            crop_x,
            crop_y,
            crop_width,
            crop_height,
            exposure_ev,
            temperature,
            tint,
            highlights,
            shadows,
            contrast,
            saturation,
            black_and_white,
            sepia,
            vignette_amount,
            vignette_size,
            red_eye,
        } = settings;
        RenderSettings {
            rotate,
            flip_h,
            flip_v,
            straighten,
            crop_x,
            crop_y,
            crop_width,
            crop_height,
            exposure_ev,
            temperature,
            tint,
            highlights,
            shadows,
            contrast,
            saturation,
            black_and_white,
            sepia,
            vignette_amount,
            vignette_size,
            red_eye: red_eye
                .as_slice()
                .iter()
                .map(|&[x, y, radius]| RedEyeCircle { x, y, radius })
                .collect(),
        }
    }
}

/// What the Editor can show of a photo (EDT-1).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OpenedPhoto {
    /// Decoded: its preview is at `seura://â€¦/preview`.
    #[serde(rename_all = "camelCase")]
    Opened {
        /// The preview's size.
        width: u32,
        height: u32,
        /// The photo's own upright size, for zooming (EDT-1).
        full_width: u32,
        full_height: u32,
        settings: RenderSettings,
        /// What Undo and Redo would undo or redo (EDT-9).
        steps: EditSteps,
        /// Why the photo can't be edited, if it can't: its edit file can't
        /// be read, and is never overwritten (FIL-4).
        problem: Option<String>,
    },
    /// Only in the cloud, and not read: ask again with `download` to read
    /// it, which downloads it (LIB-9), as in the Viewer.
    #[serde(rename_all = "camelCase")]
    CloudOnly {
        /// In bytes, from the placeholder: what the download will be.
        size: f64,
    },
}

/// What the Viewer can show of a photo (BRW-5).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewedPhoto {
    /// Decoded: its pixels are at `seura://…/view-<id>`.
    #[serde(rename_all = "camelCase")]
    Shown {
        width: u32,
        height: u32,
        /// The photo's own upright size, for zooming.
        full_width: u32,
        full_height: u32,
        settings: RenderSettings,
    },
    /// Only in the cloud, and not read: ask again with `download` to read
    /// it, which downloads it (LIB-9).
    #[serde(rename_all = "camelCase")]
    CloudOnly {
        /// In bytes, from the placeholder: what the download will be.
        size: f64,
    },
}

/// How long the Viewer waits for a cloud-only photo before saying it
/// couldn't be downloaded. Neither system reports progress (LIB-9), so this
/// is generous: about 1 Mbit/s for a 20 MB photo. With no connection at all,
/// it's [`crate::downloads::OFFLINE_WAIT`].
pub(crate) const DOWNLOAD_WAIT: Duration = Duration::from_secs(180);

/// Shows photo `id` in the Viewer, decoded to fit an area of `width` ×
/// `height` device pixels (DSP-1), and decodes `neighbors` ahead (PRF-5).
/// A cloud-only photo is read, downloading it, only with `download`, and
/// then waited for at most [`DOWNLOAD_WAIT`]; neighbors in the cloud are
/// never decoded ahead (LIB-9).
#[tauri::command]
#[specta::specta]
pub async fn view_photo(
    app: AppHandle,
    id: u32,
    neighbors: Vec<u32>,
    width: u32,
    height: u32,
    download: bool,
) -> Result<ViewedPhoto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let wanted = |id: u32| viewable(&app, id);
        let (photo, cloud_only, size) = wanted(id).ok_or("that photo isn't in the library")?;
        let neighbors: Vec<Wanted> = neighbors
            .into_iter()
            .filter_map(wanted)
            .filter(|(_, cloud_only, _)| !cloud_only)
            .map(|(wanted, _, _)| wanted)
            .collect();
        if cloud_only && !download {
            return Ok(ViewedPhoto::CloudOnly { size: size as f64 });
        }
        let shown = if cloud_only {
            // Read on a thread of its own, so a download that never ends
            // doesn't hold the Viewer: past the wait, its result is dropped.
            let (sender, receiver) = std::sync::mpsc::channel();
            let handle = app.clone();
            std::thread::spawn(move || {
                let shown = handle
                    .state::<Viewer>()
                    .show(&photo, &neighbors, (width, height));
                if shown.is_ok() {
                    seura_library::mark_read(&photo.path);
                }
                handle
                    .state::<Library>()
                    .downloaded(&handle, PhotoId::new(id));
                let _ = sender.send(shown);
            });
            crate::downloads::wait_for(&receiver, || false)
                .map_err(|_| "the photo couldn't be downloaded".to_string())??
        } else {
            app.state::<Viewer>()
                .show(&photo, &neighbors, (width, height))?
        };
        app.state::<Library>()
            .learned_dimensions(PhotoId::new(id), (shown.full_width, shown.full_height));
        Ok(ViewedPhoto::Shown {
            width: shown.width,
            height: shown.height,
            full_width: shown.full_width,
            full_height: shown.full_height,
            settings: shown.settings.into(),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A photo the Viewer may read, whether it's only in the cloud, and its
/// size. Whether it's in the cloud is asked of the file itself, which only
/// reads its attributes: one downloaded since the last scan opens at once.
fn viewable(app: &AppHandle, id: u32) -> Option<(Wanted, bool, u64)> {
    let (path, indexed, size) = {
        let library = app.state::<Library>();
        let index = library.index.read().expect("index lock");
        let photo = index.photo(PhotoId::new(id))?;
        (index.path(PhotoId::new(id))?, photo.placeholder, photo.size)
    };
    let cloud_only =
        std::fs::metadata(&path).map_or(indexed, |metadata| is_cloud_only(&path, &metadata));
    Some((Wanted { id, path }, cloud_only, size))
}

/// A part of a photo, cut for the Viewer.
#[derive(Clone, Debug, Serialize, Type)]
pub struct RegionSize {
    pub width: u32,
    pub height: u32,
}

/// Zoomed in (BRW-5): cuts the part of photo `id` at `x`, `y`, `width` ×
/// `height` (in its own upright pixels) at full resolution, scaled to
/// `outWidth` × `outHeight` but never enlarged, for `seura://…/view-region`.
/// Never for a cloud-only photo (LIB-9).
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn view_region(
    app: AppHandle,
    id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    out_width: u32,
    out_height: u32,
) -> Result<RegionSize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (photo, cloud_only, _) = viewable(&app, id).ok_or("that photo isn't in the library")?;
        if cloud_only {
            return Err("that photo is only in the cloud".into());
        }
        let region = seura_image::Region {
            x,
            y,
            width,
            height,
        };
        let (width, height) = app
            .state::<Viewer>()
            .region(&photo, region, out_width, out_height)?;
        Ok(RegionSize { width, height })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The Viewer closed: its decoded photos are let go.
#[tauri::command]
#[specta::specta]
pub fn close_viewer(viewer: State<'_, Viewer>) {
    viewer.close();
}

/// Opens a photo in the Editor, with a preview that fits an area of `width`
/// × `height` device pixels (the stage's size × the device pixel ratio,
/// DSP-1) as its edits turn it. A cloud-only photo is read, downloading it,
/// only with `download`, and waited for as the Viewer waits (LIB-9).
#[tauri::command]
#[specta::specta]
pub async fn open_photo(
    app: AppHandle,
    id: u32,
    width: u32,
    height: u32,
    download: bool,
) -> Result<OpenedPhoto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (wanted, cloud_only, size) =
            viewable(&app, id).ok_or("that photo isn't in the library")?;
        if cloud_only && !download {
            return Ok(OpenedPhoto::CloudOnly { size: size as f64 });
        }
        let dimensions = {
            let library = app.state::<Library>();
            let index = library.index.read().expect("index lock");
            index
                .photo(PhotoId::new(id))
                .and_then(|photo| photo.dimensions)
        };
        let open = move |app: &AppHandle| {
            let path = wanted.path.clone();
            let opened =
                app.state::<Editor>()
                    .open(wanted.id, wanted.path, (width, height), dimensions);
            if opened.is_ok() {
                seura_library::mark_read(&path);
            }
            opened
        };
        let opened = if cloud_only {
            // On a thread of its own, as in the Viewer, so a download that
            // never ends doesn't hold the Editor.
            let (sender, receiver) = std::sync::mpsc::channel();
            let handle = app.clone();
            std::thread::spawn(move || {
                let opened = open(&handle);
                handle
                    .state::<Library>()
                    .downloaded(&handle, PhotoId::new(id));
                let _ = sender.send(opened);
            });
            crate::downloads::wait_for(&receiver, || false)
                .map_err(|_| "the photo couldn't be downloaded".to_string())??
        } else {
            open(&app)?
        };
        crate::menu::edit_steps_changed(&app, &opened.steps);
        Ok(OpenedPhoto::Opened {
            width: opened.width,
            height: opened.height,
            full_width: opened.full_width,
            full_height: opened.full_height,
            settings: opened.settings.into(),
            steps: opened.steps,
            problem: opened.problem,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The open photo's crop ratio lock (`seura.crop`'s `aspect`), for crop
/// mode to show the ratio chosen (EDT-2).
#[tauri::command]
#[specta::specta]
pub fn crop_aspect(editor: State<'_, Editor>, id: u32) -> Option<String> {
    editor.crop_aspect(id)
}

/// Zoomed in (EDT-1): cuts the part of the open photo `id` at `x`, `y`,
/// `width` × `height` (in its own upright pixels) at full resolution,
/// scaled to `outWidth` × `outHeight` but never enlarged, for
/// `seura://…/preview-region`, as the Viewer's `view_region` does.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn editor_region(
    app: AppHandle,
    id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    out_width: u32,
    out_height: u32,
) -> Result<RegionSize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let region = seura_image::Region {
            x,
            y,
            width,
            height,
        };
        let (width, height) = app
            .state::<Editor>()
            .region(id, region, out_width, out_height)?;
        Ok(RegionSize { width, height })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The Editor let photo `id` go: closed, or moved on to another.
#[tauri::command]
#[specta::specta]
pub fn close_photo(app: AppHandle, editor: State<'_, Editor>, id: u32) {
    // The Edit menu names the Library's undo again.
    if editor.close(id) {
        app.state::<Library>().show_history(&app);
    }
}

/// A change made in the Editor (EDT-5).
#[derive(Clone, Debug, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PhotoEdit {
    /// What's copied, onto this photo (PRE-1): a step in its own history.
    Paste { choices: PasteChoices },
    /// The preset with this name, onto this photo (PRE-4): a step in its
    /// own history.
    Preset { name: String },
    /// `seura.exposure`, in stops.
    Brightness { ev: f64 },
    /// `seura.contrast`, −100 to 100.
    Contrast { amount: f64 },
    /// `seura.highlights`, −100 to 100.
    Highlights { amount: f64 },
    /// `seura.shadows`, −100 to 100.
    Shadows { amount: f64 },
    /// `seura.whiteBalance` from the Temperature slider: both its
    /// settings, −100 to 100.
    Temperature { temperature: f64, tint: f64 },
    /// The same, from the Tint slider.
    Tint { temperature: f64, tint: f64 },
    /// `seura.saturation`, −100 to 100.
    Saturation { amount: f64 },
    /// `seura.blackAndWhite`, 0 to 100; 0 turns it off (EDT-6).
    BlackAndWhite { strength: f64 },
    /// `seura.sepia`, 0 to 100; 0 turns it off.
    Sepia { strength: f64 },
    /// `seura.vignette`: amount −100 to 100, 0 turning it off, and size 0
    /// to 100.
    Vignette { amount: f64, size: f64 },
    /// Rotate or flip (EDT-4), from what the Editor shows.
    Turn { turn: crate::editor::Turn },
    /// Crop mode's Done (EDT-2, EDT-3).
    Crop { crop: crate::editor::CropEdit },
    /// Red-eye mode's Done (EDT-7): every circle, none to remove them all.
    RedEye { regions: Vec<RedEyeCircle> },
    /// Enhance (EDT-12), which the core works out from the photo.
    Enhance,
}

/// What saving an Editor change did.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EditSaved {
    /// Written, or already as asked; with what Undo and Redo would do now,
    /// and the settings the Editor shows, if the photo is still open: a
    /// turn's are the core's to work out.
    Saved {
        steps: Option<EditSteps>,
        settings: Option<RenderSettings>,
    },
    /// In a read-only folder (TAG-7).
    ReadOnly,
    /// Its edit file can't be read, so it's left alone (FIL-4).
    Unreadable,
    /// Anything else, such as a full drive, or the file changing on disk
    /// meanwhile.
    Failed { reason: String },
    /// The preset to apply can't be; nothing changed (PRE-4).
    Preset { problem: PresetProblem },
}

/// Saves a change to photo `id`'s edits (EDT-11), through the one write
/// path for edit files. The Editor sends it within a second of the last
/// change, and a slider drag as one change when it ends (edit format,
/// "History").
#[tauri::command]
#[specta::specta]
pub async fn edit_photo(app: AppHandle, id: u32, edit: PhotoEdit) -> Result<EditSaved, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let change = |action| crate::editor::Change::Set(action);
        let change = match edit {
            PhotoEdit::Turn { turn } => crate::editor::Change::Turn(turn),
            PhotoEdit::Crop { crop } => crate::editor::Change::Crop(crop),
            PhotoEdit::Enhance => crate::editor::Change::Enhance,
            PhotoEdit::Paste { choices } => crate::editor::Change::Paste(choices.into()),
            PhotoEdit::Preset { name } => match app.state::<Presets>().load(&name) {
                Ok((copied, groups)) => crate::editor::Change::Preset(copied, groups),
                Err(problem) => return EditSaved::Preset { problem },
            },
            PhotoEdit::RedEye { regions } => change(crate::editor::red_eye_action(
                &regions
                    .iter()
                    .map(|circle| seura_edit::RedEyeRegion {
                        x: f64::from(circle.x),
                        y: f64::from(circle.y),
                        radius: f64::from(circle.radius),
                    })
                    .collect::<Vec<_>>(),
            )),
            PhotoEdit::Brightness { ev } => change(crate::editor::exposure_action(ev)),
            PhotoEdit::Contrast { amount } => change(crate::editor::slider_action(
                "Contrast",
                CoreOperation::Contrast(Amount { amount }),
            )),
            PhotoEdit::Highlights { amount } => change(crate::editor::slider_action(
                "Highlights",
                CoreOperation::Highlights(Amount { amount }),
            )),
            PhotoEdit::Shadows { amount } => change(crate::editor::slider_action(
                "Shadows",
                CoreOperation::Shadows(Amount { amount }),
            )),
            PhotoEdit::Temperature { temperature, tint } => change(crate::editor::slider_action(
                "Temperature",
                CoreOperation::WhiteBalance(WhiteBalance { temperature, tint }),
            )),
            PhotoEdit::Tint { temperature, tint } => change(crate::editor::slider_action(
                "Tint",
                CoreOperation::WhiteBalance(WhiteBalance { temperature, tint }),
            )),
            PhotoEdit::Saturation { amount } => change(crate::editor::slider_action(
                "Saturation",
                CoreOperation::Saturation(Amount { amount }),
            )),
            PhotoEdit::BlackAndWhite { strength } => change(crate::editor::slider_action(
                "Black and white",
                CoreOperation::BlackAndWhite(Strength { strength }),
            )),
            PhotoEdit::Sepia { strength } => change(crate::editor::slider_action(
                "Sepia",
                CoreOperation::Sepia(Strength { strength }),
            )),
            PhotoEdit::Vignette { amount, size } => change(crate::editor::slider_action(
                "Vignette",
                CoreOperation::Vignette(Vignette { amount, size }),
            )),
        };
        let library = app.state::<Library>();
        match app.state::<Editor>().edit(&app, &library, id, &change) {
            Ok((steps, settings)) => {
                crate::menu::edit_steps_changed(&app, &steps);
                EditSaved::Saved {
                    steps: Some(steps),
                    settings: Some(settings.into()),
                }
            }
            Err(Problem::ReadOnly) => EditSaved::ReadOnly,
            Err(Problem::Unreadable) => EditSaved::Unreadable,
            Err(problem) => EditSaved::Failed {
                reason: reason(problem),
            },
        }
    })
    .await
    .map_err(|error| error.to_string())
}

/// Why a change to a photo's edit file couldn't be made, for a message.
fn reason(problem: Problem) -> String {
    match problem {
        Problem::ReadOnly => "its folder is read-only".into(),
        Problem::Unreadable => "its edit file can't be read".into(),
        Problem::ChangedOnDisk => "its edit file changed on disk meanwhile".into(),
        Problem::Gone => "it's no longer in the library".into(),
        Problem::CloudOnly => "it's only in the cloud".into(),
        Problem::Failed(reason) => reason,
    }
}

/// What undo or redo in the Editor did (EDT-9).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EditStepped {
    /// The change with this label was undone or redone.
    #[serde(rename_all = "camelCase")]
    Done {
        label: String,
        /// What it was, when it changed the rating or tags, which the
        /// Editor doesn't show.
        detail: Option<ChangeDetail>,
        settings: RenderSettings,
        steps: EditSteps,
    },
    /// Nothing to undo or redo.
    Nothing,
    /// The edit file was changed without updating its history, so the
    /// change wasn't undone or redone, and the history that no longer
    /// matched is gone (edit format, "History").
    #[serde(rename_all = "camelCase")]
    Discarded {
        settings: RenderSettings,
        steps: EditSteps,
    },
    /// In a read-only folder (TAG-7).
    ReadOnly,
    /// Its edit file can't be read, so it's left alone (FIL-4).
    Unreadable,
    Failed {
        reason: String,
    },
}

/// Undoes the last change to photo `id`, open in the Editor, from its own
/// history, or with `undo` false redoes the last undone (EDT-9). The
/// history is the edit file's, shared with the Library's undo.
#[tauri::command]
#[specta::specta]
pub async fn step_edit(app: AppHandle, id: u32, undo: bool) -> Result<EditStepped, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        stepped(&app, app.state::<Editor>().step(&app, &library, id, undo))
    })
    .await
    .map_err(|error| error.to_string())
}

/// Reverts photo `id`, open in the Editor, to the original (EDT-10): one
/// change in its history, so it can be undone. Tags and rating stay. The
/// Editor confirms first.
#[tauri::command]
#[specta::specta]
pub async fn revert_photo(app: AppHandle, id: u32) -> Result<EditStepped, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        stepped(&app, app.state::<Editor>().revert(&app, &library, id))
    })
    .await
    .map_err(|error| error.to_string())
}

/// After photo `id`'s edit file changed outside Seura while it's open in
/// the Editor (FIL-3; user flows, flow 11): with `keep`, writes the
/// Editor's edits back over the other, as one change that can be undone;
/// otherwise loads the other.
#[tauri::command]
#[specta::specta]
pub async fn resolve_outside_change(
    app: AppHandle,
    id: u32,
    keep: bool,
) -> Result<EditStepped, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Library>();
        stepped(
            &app,
            app.state::<Editor>().resolve(&app, &library, id, keep),
        )
    })
    .await
    .map_err(|error| error.to_string())
}

/// What an undo, redo, or revert in the Editor did, for the UI.
fn stepped(app: &AppHandle, result: Result<crate::editor::Stepped, Problem>) -> EditStepped {
    match result {
        Ok(stepped) => {
            crate::menu::edit_steps_changed(app, &stepped.steps);
            let settings = stepped.settings.into();
            let steps = stepped.steps;
            match stepped.step {
                seura_edit::Step::Done(label) => EditStepped::Done {
                    label,
                    detail: stepped.detail,
                    settings,
                    steps,
                },
                seura_edit::Step::Nothing => EditStepped::Nothing,
                seura_edit::Step::Discarded => EditStepped::Discarded { settings, steps },
            }
        }
        Err(Problem::ReadOnly) => EditStepped::ReadOnly,
        Err(Problem::Unreadable) => EditStepped::Unreadable,
        Err(problem) => EditStepped::Failed {
            reason: reason(problem),
        },
    }
}

/// What the Export dialog opens with (EXP-1, EXP-2, LIB-9).
#[tauri::command(async)]
#[specta::specta]
pub fn export_start(app: AppHandle, ids: Vec<u32>) -> ExportStart {
    let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
    app.state::<Exporting>().start(&app, &ids)
}

/// Asks for a folder to export to with the system's dialog, starting from the
/// one shown. Returns the new one, or `None` if the user cancels.
#[tauri::command]
#[specta::specta]
pub async fn choose_export_folder(app: AppHandle) -> Result<Option<String>, String> {
    let from = app.state::<Exporting>().destination();
    let Some(folder) = pick_folder_from(&app, from).await? else {
        return Ok(None);
    };
    let shown = display(&folder);
    app.state::<Exporting>().choose(folder);
    Ok(Some(shown))
}

/// Exports photos to the folder chosen (EXP-1, EXP-6). It takes as long as they
/// do; [`stop_export`] ends it early.
#[tauri::command]
#[specta::specta]
pub async fn export_photos(
    app: AppHandle,
    ids: Vec<u32>,
    choices: ExportChoices,
) -> Result<ExportReport, String> {
    let _under_way = crate::updates::export_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<PhotoId> = ids.into_iter().map(PhotoId::new).collect();
        app.state::<Exporting>().run(&app, &ids, &choices)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Stops the export: nothing more is exported, and a download in progress
/// isn't waited for. Files already written stay (EXP-6).
#[tauri::command]
#[specta::specta]
pub fn stop_export(exporting: State<'_, Exporting>) {
    exporting.stop();
}

/// Shows the last export's files in Explorer or Finder (EXP-6).
#[tauri::command(async)]
#[specta::specta]
pub fn show_exported(exporting: State<'_, Exporting>) -> Result<(), String> {
    tauri_plugin_opener::reveal_items_in_dir(exporting.written()).map_err(|error| error.to_string())
}

/// The system's text size as a scale, 1 at the default (ACC-3). Windows
/// reads it from "Text size" in Accessibility settings. macOS has no
/// system-wide text size that apps can read, so it's always 1 there.
#[tauri::command]
#[specta::specta]
pub fn text_scale() -> f64 {
    #[cfg(target_os = "windows")]
    {
        windows::UI::ViewManagement::UISettings::new()
            .and_then(|settings| settings.TextScaleFactor())
            .unwrap_or(1.0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        1.0
    }
}

/// The operating system's region as a BCP 47 tag, such as `de-DE`, for
/// formatting dates, numbers, and sizes (ACC-6). The interface itself is in
/// English; the web view's own locale follows the display language.
#[tauri::command]
#[specta::specta]
pub fn region() -> String {
    crate::locale::region()
}

/// Developer switches, from environment variables.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DevOptions {
    /// `SEURA_PREVIEW=webgl2` forces the WebGL2 preview on a web view with
    /// WebGPU, to check the fallback (M1 slice 5).
    pub force_webgl2: bool,
    /// `SEURA_RENDER_CHECK=1` runs the render check instead of the app.
    pub render_check: bool,
    /// `SEURA_LOCALE=pseudo` pseudo-translates every string, to check that
    /// longer translations fit (ACC-7).
    pub pseudo_locale: bool,
    /// The settings the render check uses, so both sides agree.
    pub check_settings: RenderSettings,
    /// `SEURA_MEASURE=1` runs the measurement script (M2 slice 10).
    pub measure: bool,
    /// `SEURA_MEASURE=sliders` runs the Editor's instead (PRF-6).
    pub measure_sliders: bool,
    /// `SEURA_MEASURE=export` saves a preset, applies it, and exports,
    /// timing the export (M5 slice 9).
    pub measure_export: bool,
    /// Every switch that changes how the app behaves, as `NAME=value`, so
    /// the UI can say they're on: they're easy to leave set by accident.
    pub active: Vec<String>,
}

/// The developer switches that change the app's behavior.
const SWITCHES: [&str; 8] = [
    "SEURA_HEIF_DECODER",
    "SEURA_PREVIEW",
    crate::locale::LOCALE_SWITCH,
    welcome::WELCOME_SWITCH,
    crate::locations::DATA_SWITCH,
    crate::measure::MEASURE_SWITCH,
    crate::updates::MANIFEST_SWITCH,
    crate::updates::KEY_SWITCH,
];

/// The switches that are set, as `NAME=value`.
pub fn active_switches() -> Vec<String> {
    SWITCHES
        .iter()
        .filter_map(|name| {
            let value = std::env::var(name).ok()?;
            Some(format!("{name}={value}"))
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub fn dev_options() -> DevOptions {
    DevOptions {
        force_webgl2: std::env::var("SEURA_PREVIEW").as_deref() == Ok("webgl2"),
        render_check: render_check_mode(),
        pseudo_locale: crate::locale::pseudo(),
        check_settings: seura_render::check::CHECK_SETTINGS.into(),
        measure: crate::measure::active(),
        measure_sliders: crate::measure::sliders(),
        measure_export: crate::measure::export(),
        active: active_switches(),
    }
}

/// How far scanning and thumbnails have got, now, for the measurement script.
#[tauri::command(async)]
#[specta::specta]
pub fn scan_progress(library: State<'_, Library>) -> crate::library::ScanProgress {
    library.progress_now()
}

/// Milliseconds since the app started, for the measurement script.
#[tauri::command]
#[specta::specta]
pub fn measure_elapsed() -> f64 {
    crate::measure::elapsed_ms()
}

/// The UI has saved what was waiting, so the app can exit (#174).
#[tauri::command]
#[specta::specta]
pub fn finish_quit(app: AppHandle) {
    crate::quitting::finish(&app);
}

/// The measurement script's results, as JSON: written with the core's
/// memory to `measurement.json` in Seura's folder, and then the app quits.
/// Only while `SEURA_MEASURE=1`.
#[tauri::command]
#[specta::specta]
pub fn measure_report(app: AppHandle, report: String) -> Result<(), String> {
    if !crate::measure::active() {
        return Err("not measuring".into());
    }
    crate::measure::report(&app, &report)
}

/// The render check: one preview path's render of the check image, as 8-bit
/// RGBA, compared with wgpu's. Returns the largest difference.
#[tauri::command]
#[specta::specta]
pub async fn check_render(
    app: AppHandle,
    backend: String,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
) -> Result<u8, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Editor>()
            .check_render(backend, width, height, pixels)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Ends the render check: the app exits, with status 0 only if every
/// preview path that ran matched export and nothing went wrong. Paths the
/// web view doesn't have are listed, not failed. Does nothing outside the check.
#[tauri::command]
#[specta::specta]
pub fn finish_render_check(app: AppHandle, skipped: Vec<String>, problems: Vec<String>) {
    if !render_check_mode() {
        return;
    }
    for path in &skipped {
        println!("render check, {path}: not available in this web view");
    }
    for problem in &problems {
        println!("render check: {problem}");
    }
    let passed = problems.is_empty() && app.state::<Editor>().checks_passed();
    println!("render check {}", if passed { "passed" } else { "FAILED" });
    app.exit(if passed { 0 } else { 1 });
}

fn render_check_mode() -> bool {
    std::env::var("SEURA_RENDER_CHECK").as_deref() == Ok("1")
}

/// The Welcome screen's facts: whether it's a first run, Seura's folder,
/// the suggested Pictures folder, and whether the cache would be synced
/// (SET-1).
#[tauri::command]
#[specta::specta]
pub fn welcome(app: AppHandle) -> Result<welcome::WelcomeInfo, String> {
    welcome::info(&app).map_err(|error| error.to_string())
}

/// Add another folder, on the Welcome screen: the system's folder dialog,
/// and the folder offered to the UI by id.
#[tauri::command]
#[specta::specta]
pub async fn welcome_add_folder(app: AppHandle) -> Result<Option<welcome::Choice>, String> {
    Ok(pick_folder(&app)
        .await?
        .map(|path| welcome::offer_folder(&app, path, false)))
}

/// Store thumbnails somewhere else, on the Welcome screen (SET-1).
#[tauri::command]
#[specta::specta]
pub async fn welcome_choose_cache(app: AppHandle) -> Result<Option<welcome::Choice>, String> {
    Ok(pick_folder(&app)
        .await?
        .map(|path| welcome::offer_folder(&app, path, true)))
}

/// Get started: the chosen folders (by id), the update choice (SET-4), and
/// the cache location if the user chose one.
#[tauri::command]
#[specta::specta]
pub async fn finish_welcome(
    app: AppHandle,
    folders: Vec<u32>,
    check_for_updates: bool,
    cache: Option<u32>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        welcome::finish(&app, &folders, check_for_updates, cache)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What the Settings page shows (SET-2), apart from the library folders,
/// which [`folders`] gives, and the cache's size, which [`cache_size`] adds
/// up.
#[tauri::command]
#[specta::specta]
pub fn settings_page(app: AppHandle) -> Result<crate::settings_page::SettingsPage, String> {
    crate::settings_page::page(&app).map_err(|error| error.to_string())
}

/// The cache's size in bytes (SET-2), added up off the main thread.
#[tauri::command]
#[specta::specta]
pub async fn cache_size(app: AppHandle) -> Result<f64, String> {
    tauri::async_runtime::spawn_blocking(move || crate::settings_page::cache_size(&app))
        .await
        .map_err(|error| error.to_string())?
        .map(|bytes| bytes as f64)
        .map_err(|error| error.to_string())
}

/// Sets what the Export dialog opens with, from Settings (SET-2, EXP-2).
#[tauri::command]
#[specta::specta]
pub fn set_export_defaults(app: AppHandle, choices: ExportChoices) -> Result<(), String> {
    crate::settings_page::set_export(&app, &choices)
}

/// Turns update checks on or off, from Settings (SET-2, SET-4).
#[tauri::command]
#[specta::specta]
pub fn set_check_for_updates(app: AppHandle, on: bool) -> Result<(), String> {
    crate::settings_page::set_check_for_updates(&app, on)
}

/// What's known about updates, without asking anyone (SET-4).
#[tauri::command]
#[specta::specta]
pub fn update_status(app: AppHandle) -> UpdateStatus {
    crate::updates::status(&app)
}

/// Check now (SET-4): asks the website for the newest version.
#[tauri::command]
#[specta::specta]
pub async fn check_for_updates(app: AppHandle) {
    crate::updates::check(&app, true).await;
}

/// Downloads and verifies the version found; the status says how it goes.
#[tauri::command]
#[specta::specta]
pub async fn install_update(app: AppHandle) {
    crate::updates::install(&app).await;
}

/// Stops the update's download.
#[tauri::command]
#[specta::specta]
pub fn cancel_update(app: AppHandle) {
    crate::updates::cancel(&app);
}

/// Not now, or Later once the update is ready.
#[tauri::command]
#[specta::specta]
pub fn put_off_update(app: AppHandle) {
    crate::updates::put_off(&app);
}

/// Restart now: saves what's waiting, installs the update, and starts it.
#[tauri::command]
#[specta::specta]
pub fn restart_to_update(app: AppHandle) {
    crate::updates::restart(&app);
}

/// Whether the UI could save what was waiting before the update.
#[tauri::command]
#[specta::specta]
pub fn update_saved(app: AppHandle, saved: bool) {
    crate::updates::saved(&app, saved);
}

/// What's new: the release notes of the version found, in the browser.
#[tauri::command]
#[specta::specta]
pub fn open_release_notes(app: AppHandle) -> Result<(), String> {
    let address = crate::updates::release_notes(&app).ok_or("there's no update")?;
    tauri_plugin_opener::open_url(address, None::<&str>).map_err(|error| error.to_string())
}

/// Whether a review is open, which an update waits for (SET-4).
#[tauri::command]
#[specta::specta]
pub fn reviewing(app: AppHandle, on: bool) {
    crate::updates::reviewing(&app, on);
}

/// Opens Seura's own folder in Explorer or Finder, from Settings (SET-2).
#[tauri::command]
#[specta::specta]
pub fn open_seura_folder(app: AppHandle) -> Result<(), String> {
    let folder = crate::locations::seura_folder(&app).map_err(|error| error.to_string())?;
    tauri_plugin_opener::open_path(&folder, None::<&str>).map_err(|error| error.to_string())
}

/// Move… for the cache, from Settings (SET-2): asks for a place with the
/// system's dialog, then moves the cache to a folder of its own there
/// (decision 0019), saying how far it has got. `None` if the user cancels.
#[tauri::command]
#[specta::specta]
pub async fn move_cache(app: AppHandle) -> Result<Option<crate::cache::CacheMoved>, String> {
    let Some(picked) = pick_folder(&app).await? else {
        return Ok(None);
    };
    let _under_way = crate::updates::batch_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || crate::cache::move_to(&app, &picked).map(Some))
        .await
        .map_err(|error| error.to_string())?
}

/// Clears the cache, from Settings once confirmed (SET-2, decision 0018).
#[tauri::command]
#[specta::specta]
pub async fn clear_cache(app: AppHandle) -> Result<(), String> {
    let _under_way = crate::updates::batch_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || crate::cache::clear(&app))
        .await
        .map_err(|error| error.to_string())?
}

/// What Clean up would remove (CLN-3).
#[tauri::command]
#[specta::specta]
pub async fn cleanup_preview(
    app: AppHandle,
    place: CleanupWhere,
) -> Result<CleanupSummary, String> {
    tauri::async_runtime::spawn_blocking(move || crate::cleanup::preview(&app, &place))
        .await
        .map_err(|error| error.to_string())?
}

/// Removes what was chosen in Clean up, once confirmed (CLN-2, CLN-4).
#[tauri::command]
#[specta::specta]
pub async fn clean_up(
    app: AppHandle,
    place: CleanupWhere,
    choices: CleanupChoices,
) -> Result<CleanupDone, String> {
    let _under_way = crate::updates::batch_under_way(&app);
    tauri::async_runtime::spawn_blocking(move || crate::cleanup::run(&app, &place, choices))
        .await
        .map_err(|error| error.to_string())?
}

/// Whether the Library is showing with nothing over it, so the macOS menu
/// bar's Clean Up… can be turned on or off.
#[tauri::command]
#[specta::specta]
pub fn library_showing(app: AppHandle, showing: bool) {
    crate::menu::library_showing(&app, showing);
}

/// The system's folder dialog (ACC-4), or `None` if the user cancels.
async fn pick_folder(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    pick_folder_from(app, None).await
}

/// The system's folder dialog, starting from `from`, if it's still there.
async fn pick_folder_from(
    app: &AppHandle,
    from: Option<PathBuf>,
) -> Result<Option<PathBuf>, String> {
    // Native dialogs must run on the main thread (macOS requires it).
    let (send, receive) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let dialog = rfd::FileDialog::new();
        let dialog = match from.filter(|folder| folder.is_dir()) {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        };
        let _ = send.send(dialog.pick_folder());
    })
    .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || receive.recv().ok().flatten())
        .await
        .map_err(|error| error.to_string())
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_named_from_its_library_folder_down() {
        let root = Path::new("C:/Users/Nevada/Pictures");
        assert_eq!(
            folder_names(Some(root), &root.join("2026").join("Summer")),
            ["Pictures", "2026", "Summer"]
        );
        assert_eq!(folder_names(Some(root), root), ["Pictures"]);
        assert_eq!(folder_names(None, Path::new("D:/Scans")), ["Scans"]);
    }

    #[test]
    fn the_text_scale_is_readable_and_sensible() {
        let scale = super::text_scale();
        assert!((1.0..=2.25).contains(&scale), "{scale}");
    }

    #[test]
    fn app_version_matches_the_package() {
        assert_eq!(super::app_version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_filter_resolves_against_the_index() {
        let index = seura_library::Index::new();
        assert_eq!(
            PhotoFilter::default().resolve(&index),
            Some(Filter::default())
        );
        // A tag no photo has matches nothing, rather than being ignored (FND-1).
        let gone = PhotoFilter {
            tags: vec!["beach".into()],
            ..PhotoFilter::default()
        };
        assert_eq!(gone.resolve(&index), None);
        // One date alone leaves the other side open.
        let since = PhotoFilter {
            min_rating: 3,
            edited: Some(false),
            taken_from: Some(1_000.0),
            ..PhotoFilter::default()
        };
        assert_eq!(
            since.resolve(&index),
            Some(Filter {
                min_rating: 3,
                tags: Vec::new(),
                edited: Some(false),
                taken: Some((1_000, i64::MAX)),
            })
        );
    }

    #[test]
    fn the_tag_picker_offers_shared_partial_and_matching_tags() {
        use seura_library::{Change, Index};
        let dir = tempfile::tempdir().unwrap();
        for n in 1..=3 {
            let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
            bytes.extend([n; 4096]);
            std::fs::write(dir.path().join(format!("IMG_{n}.jpg")), bytes).unwrap();
        }
        let mut index = Index::new();
        index.add_root(dir.path()).unwrap();
        let root = index.roots()[0].clone();
        index.scan(&root);
        let mut ids: Vec<_> = index.photo_ids().collect();
        ids.sort_by_key(|id| index.path(*id));
        let index = std::sync::RwLock::new(index);
        let tag = |which: &[seura_library::PhotoId], tag: &str| {
            Index::change_shared(
                &index,
                which,
                &Change::AddTag(tag.into()),
                crate::editor::WRITER,
                time::OffsetDateTime::now_utc(),
                &|_| Ok(()),
            );
        };
        tag(&ids, "vacation/2026");
        tag(&ids[..1], "family");
        tag(&ids[2..], "family/kids");
        tag(&ids[2..], "beach");
        let index = index.read().unwrap();
        let chosen = [ids[0].value(), ids[1].value()];

        let all = choose_tags(&index, &chosen, String::new());
        assert_eq!(all.on_all, ["vacation/2026"]);
        assert_eq!(all.on_some.len(), 1);
        assert_eq!(
            (all.on_some[0].tag.as_str(), all.on_some[0].count),
            ("family", 1)
        );
        let others: Vec<_> = all
            .others
            .iter()
            .map(|t| (t.tag.as_str(), t.count))
            .collect();
        assert_eq!(others, [("beach", 1), ("family/kids", 1)]);
        assert!(!all.exists);

        // Typing filters, ignoring case, and says when the tag exists.
        let fam = choose_tags(&index, &chosen, "FAM".into());
        assert_eq!(fam.on_some[0].tag, "family");
        assert_eq!(fam.others.len(), 1);
        assert_eq!(fam.others[0].tag, "family/kids");
        assert!(!fam.exists);
        assert!(choose_tags(&index, &chosen, " Family ".into()).exists);
    }
}
