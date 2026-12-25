//! Updates (SET-4): checking the website for a newer version, and, when the
//! user asks, downloading, verifying and installing it. Tauri's updater does
//! the work, from Rust: the UI gets only Seura's own commands.
//!
//! - A check is one request to a fixed address. It says nothing about the
//!   user, the computer or the version, and carries no identifier (rule 6).
//! - The download stays in memory until its signature has been verified with
//!   the public key in `tauri.conf.json`, which also covers its version. On
//!   Windows the installer is then written to the temporary folder and run.
//! - Whatever edit is waiting is saved first, as when quitting (EDT-11).

#[cfg(any(target_os = "windows", test))]
use std::fs;
#[cfg(any(target_os = "windows", test))]
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};
use tauri_specta::Event;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::library::{AppSettings, Library};

/// The newest release, and the newest release or pre-release (M7 plan,
/// question 7). They change only when a release is published.
const LATEST: &str = "https://seuraphotos.app/updates/latest.json";
const BETA: &str = "https://seuraphotos.app/updates/beta.json";

/// Development builds only: another manifest to read, and the public key of
/// the packages in it, to try updating without publishing anything.
pub const MANIFEST_SWITCH: &str = "SEURA_UPDATES";
pub const KEY_SWITCH: &str = "SEURA_UPDATES_KEY";

/// Between checks at launch.
const BETWEEN_CHECKS: time::Duration = time::Duration::days(1);
/// How long a check may take, and how long a download may stand still.
const CHECK_LIMIT: Duration = Duration::from_secs(20);
const STALL_LIMIT: Duration = Duration::from_secs(30);

/// A newer version the user can install.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
}

/// What the UI shows about updates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// When a check last got an answer, as RFC 3339 in UTC.
    pub last_checked: Option<String>,
    pub available: Option<AvailableUpdate>,
    /// The user chose Not now: only Settings offers it until the next launch.
    pub dismissed: bool,
    pub installing: bool,
}

/// The status changed: a version was found, put off, or began installing.
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChanged {
    pub status: UpdateStatus,
}

/// How much of the update has arrived, in percent; none if the server didn't
/// say how big it is.
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub percent: Option<u8>,
}

/// The update couldn't be installed after the download, and Seura carries on.
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFailed {
    pub reason: String,
}

#[derive(Default)]
pub struct Updates {
    found: Mutex<Found>,
    /// Goes up when a download starts or is cancelled, so an old one knows
    /// it isn't wanted.
    download: AtomicU64,
}

#[derive(Default)]
struct Found {
    update: Option<Update>,
    dismissed: bool,
    installing: bool,
    /// Stops the download under way.
    stop: Option<Box<dyn Fn() + Send>>,
}

/// Where this build looks: a pre-release build, below 1.0 or with a suffix,
/// is offered pre-releases too.
fn manifest_for(version: &str) -> &'static str {
    if version.starts_with("0.") || version.contains('-') {
        BETA
    } else {
        LATEST
    }
}

fn development_switch(name: &str) -> Option<String> {
    cfg!(debug_assertions)
        .then(|| std::env::var(name).ok())
        .flatten()
}

/// Whether a check is due at launch: at most once a day. A time in the
/// future, from a clock since put right, doesn't put checks off.
fn is_due(last: Option<&str>, now: OffsetDateTime) -> bool {
    last.and_then(|last| OffsetDateTime::parse(last, &Rfc3339).ok())
        .is_none_or(|last| last > now || now - last >= BETWEEN_CHECKS)
}

/// At launch, and after Welcome: clears up after an earlier update, then
/// checks if the user wants checks and one is due. A failure says nothing;
/// the next launch tries again. Development builds check only when asked, or
/// with [`MANIFEST_SWITCH`].
pub fn at_launch<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            remove_leftovers(&std::env::temp_dir());
            // The installer that has just started this version may still be
            // closing, and can't be deleted until it has.
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(60));
                if !app.state::<Updates>().installing() {
                    remove_leftovers(&std::env::temp_dir());
                }
            });
        }
        let wanted = {
            let settings = app.state::<AppSettings>();
            let file = settings.0.lock().expect("settings lock");
            file.settings.check_for_updates
                && is_due(
                    file.settings.last_update_check.as_deref(),
                    OffsetDateTime::now_utc(),
                )
        };
        let quiet = cfg!(debug_assertions) && development_switch(MANIFEST_SWITCH).is_none();
        if wanted
            && !quiet
            && !crate::measure::active()
            && let Err(error) = tauri::async_runtime::block_on(check(&app))
        {
            eprintln!("Checking for updates failed: {error}");
        }
    });
}

/// Asks the website whether there's a newer version.
pub async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<UpdateStatus, String> {
    let version = app.package_info().version.to_string();
    let manifest =
        development_switch(MANIFEST_SWITCH).unwrap_or_else(|| manifest_for(&version).to_string());
    let manifest = manifest
        .parse()
        .map_err(|error| format!("{manifest}: {error}"))?;
    let handle = app.clone();
    let mut updater = app
        .updater_builder()
        .endpoints(vec![manifest])
        .map_err(|error| error.to_string())?
        // The download has no overall limit, only one on standing still.
        .configure_client(|client| {
            client
                .connect_timeout(CHECK_LIMIT)
                .read_timeout(STALL_LIMIT)
        })
        // Windows: the updater ends the program itself once the installer
        // has started, so what quitting saves is saved here.
        .on_before_exit(move || {
            handle.state::<Library>().save();
            handle.cleanup_before_exit();
        });
    if let Some(key) = development_switch(KEY_SWITCH) {
        updater = updater.pubkey(key);
    }
    let found = updater
        .build()
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())?;
    {
        let updates = app.state::<Updates>();
        let mut state = updates.found.lock().expect("updates lock");
        // One being installed stays the one shown.
        if !state.installing {
            let version = |update: &Option<Update>| update.as_ref().map(|u| u.version.clone());
            if version(&state.update) != version(&found) {
                state.dismissed = false;
            }
            state.update = found;
        }
    }
    {
        let settings = app.state::<AppSettings>();
        let mut file = settings.0.lock().expect("settings lock");
        file.settings.last_update_check = OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .ok()
            .and_then(|now| now.format(&Rfc3339).ok());
        // Not saved, it only means another check at the next launch.
        let _ = file.save();
    }
    Ok(changed(app))
}

pub fn status<R: Runtime>(app: &AppHandle<R>) -> UpdateStatus {
    let last_checked = {
        let settings = app.state::<AppSettings>();
        let file = settings.0.lock().expect("settings lock");
        file.settings.last_update_check.clone()
    };
    let updates = app.state::<Updates>();
    let found = updates.found.lock().expect("updates lock");
    UpdateStatus {
        last_checked,
        available: found.update.as_ref().map(|update| AvailableUpdate {
            version: update.version.clone(),
        }),
        dismissed: found.dismissed,
        installing: found.installing,
    }
}

fn changed<R: Runtime>(app: &AppHandle<R>) -> UpdateStatus {
    let status = status(app);
    let _ = UpdateChanged {
        status: status.clone(),
    }
    .emit(app);
    status
}

/// Not now: the notice goes until the next launch; Settings still offers it.
pub fn dismiss<R: Runtime>(app: &AppHandle<R>) {
    app.state::<Updates>()
        .found
        .lock()
        .expect("updates lock")
        .dismissed = true;
    changed(app);
}

impl Updates {
    #[cfg(target_os = "windows")]
    fn installing(&self) -> bool {
        self.found.lock().expect("updates lock").installing
    }

    /// Takes the found update to install it, unless one is under way.
    fn begin(&self) -> Option<(Update, u64)> {
        let mut found = self.found.lock().expect("updates lock");
        if found.installing {
            return None;
        }
        let update = found.update.clone()?;
        found.installing = true;
        Some((update, self.download.fetch_add(1, Ordering::SeqCst) + 1))
    }

    fn wanted(&self, download: u64) -> bool {
        self.download.load(Ordering::SeqCst) == download
    }

    /// Ends `download`, if it's still the one under way.
    fn end(&self, download: u64) {
        let mut found = self.found.lock().expect("updates lock");
        if self.wanted(download) {
            found.installing = false;
            found.stop = None;
        }
    }
}

/// Downloads the update and verifies it, then saves what's waiting and
/// installs it, which restarts Seura. Returns once it's downloaded, or with
/// `false` if it was cancelled. Nothing is written to disk before the
/// signature is verified.
pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let updates = app.state::<Updates>();
    let Some((update, download)) = updates.begin() else {
        return Err("there's no update to install".into());
    };
    changed(app);
    let task = {
        let (app, update) = (app.clone(), update.clone());
        tauri::async_runtime::spawn(async move {
            let (mut arrived, mut said) = (0u64, None);
            update
                .download(
                    |chunk, total| {
                        arrived += chunk as u64;
                        let percent = percent(arrived, total);
                        if percent != said || arrived == chunk as u64 {
                            said = percent;
                            let _ = UpdateProgress { percent }.emit(&app);
                        }
                    },
                    || {},
                )
                .await
                .map_err(|error| error.to_string())
        })
    };
    let stop = task.inner().abort_handle();
    updates.found.lock().expect("updates lock").stop = Some(Box::new(move || stop.abort()));
    // Stopped, the task ends with an error of its own.
    match task.await.ok() {
        Some(Ok(bytes)) if updates.wanted(download) => {
            let app = app.clone();
            let then = app.clone();
            crate::quitting::request_then(&app, move || {
                put_in_place(then, &update, &bytes, download);
            });
            Ok(true)
        }
        Some(Err(error)) if updates.wanted(download) => {
            updates.end(download);
            changed(app);
            Err(error)
        }
        _ => Ok(false),
    }
}

/// Stops a download. Once the update is being put in place, it's too late.
pub fn cancel<R: Runtime>(app: &AppHandle<R>) {
    {
        let updates = app.state::<Updates>();
        let mut found = updates.found.lock().expect("updates lock");
        updates.download.fetch_add(1, Ordering::SeqCst);
        if let Some(stop) = found.stop.take() {
            stop();
        }
        found.installing = false;
    }
    changed(app);
}

fn percent(arrived: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|total| *total > 0)?;
    Some((arrived.min(total) * 100 / total) as u8)
}

/// Installs the verified update, once everything is saved. On Windows this
/// ends the program, and the installer starts the new version; on macOS the
/// app is replaced and then restarted. If it can't be, Seura carries on.
fn put_in_place<R: Runtime>(app: AppHandle<R>, update: &Update, bytes: &[u8], download: u64) {
    let updates = app.state::<Updates>();
    if updates.wanted(download) {
        match update.install(bytes) {
            Ok(()) => {
                app.request_restart();
                return;
            }
            Err(error) => {
                let _ = UpdateFailed {
                    reason: error.to_string(),
                }
                .emit(&app);
            }
        }
    }
    crate::quitting::carry_on();
    updates.end(download);
    changed(&app);
}

/// Deletes the installers left in the temporary folder by updates that have
/// run or were interrupted (decision 0013; CLAUDE.md rule 5): at launch, and
/// when Seura is uninstalled. One that's still running can't be deleted, and
/// is left for the next launch.
#[cfg(any(target_os = "windows", test))]
pub fn remove_leftovers(temp: &Path) {
    for (folder, installer) in leftovers(temp) {
        if fs::remove_file(installer).is_ok() {
            // Only ever an empty folder.
            let _ = fs::remove_dir(folder);
        }
    }
}

/// The folders in `temp` that Tauri's updater made for Seura, each with its
/// installer: named as it names them, and holding nothing else.
#[cfg(any(target_os = "windows", test))]
fn leftovers(temp: &Path) -> Vec<(PathBuf, PathBuf)> {
    let Ok(entries) = fs::read_dir(temp) else {
        return Vec::new();
    };
    entries
        .flatten()
        // A link isn't a folder here, and is never followed.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name();
            let version = version_in(name.to_str()?)?;
            let folder = entry.path();
            let mut inside = fs::read_dir(&folder).ok()?;
            let (only, more) = (inside.next()?.ok()?, inside.next());
            let expected = format!("{NAME}-{version}-installer.exe");
            (more.is_none()
                && only.file_name().to_str() == Some(&expected)
                && only.file_type().is_ok_and(|kind| kind.is_file()))
            .then(|| (folder, only.path()))
        })
        .collect()
}

/// `productName` in `tauri.conf.json`, which the updater's folders start with.
#[cfg(any(target_os = "windows", test))]
const NAME: &str = "Seura Photos";

/// The version in `Seura Photos-0.6.1-updater-AbC123`, the name of a folder
/// Tauri's updater makes, or `None` for any other name.
#[cfg(any(target_os = "windows", test))]
fn version_in(folder: &str) -> Option<&str> {
    let (version, random) = folder
        .strip_prefix(NAME)?
        .strip_prefix('-')?
        .rsplit_once("-updater-")?;
    let plain = |text: &str, others: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || others.contains(c))
    };
    (version.starts_with(|c: char| c.is_ascii_digit())
        && plain(version, ".-+")
        && plain(random, ""))
    .then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pre_release_build_is_offered_pre_releases_too_set_4() {
        for version in ["0.6.0", "0.6.1", "1.0.0-beta.1", "1.1.0-rc.2"] {
            assert_eq!(manifest_for(version), BETA, "{version}");
        }
        for version in ["1.0.0", "1.2.3", "10.0.0"] {
            assert_eq!(manifest_for(version), LATEST, "{version}");
        }
    }

    #[test]
    fn checks_at_launch_are_at_most_once_a_day_set_4() {
        let now = OffsetDateTime::parse("2026-12-25T12:00:00Z", &Rfc3339).unwrap();
        assert!(is_due(None, now));
        assert!(!is_due(Some("2026-12-25T11:59:00Z"), now));
        assert!(!is_due(Some("2026-12-24T12:00:01Z"), now));
        assert!(is_due(Some("2026-12-24T12:00:00Z"), now));
        // A clock that was wrong, or text that isn't a time.
        assert!(is_due(Some("2030-01-01T00:00:00Z"), now));
        assert!(is_due(Some("yesterday"), now));
    }

    #[test]
    fn progress_is_a_percentage_when_the_size_is_known() {
        assert_eq!(percent(50, Some(200)), Some(25));
        assert_eq!(percent(300, Some(200)), Some(100));
        assert_eq!(percent(50, None), None);
        assert_eq!(percent(50, Some(0)), None);
    }

    /// The updater is set up to refuse a package that isn't signed for the
    /// version offered, or that would come over an unprotected connection.
    #[test]
    fn the_updater_is_configured_strictly() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["productName"], NAME);
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["requireSignedVersion"], true);
        assert!(
            updater["pubkey"]
                .as_str()
                .is_some_and(|key| key.len() > 100)
        );
        for name in updater.as_object().unwrap().keys() {
            assert!(!name.starts_with("dangerous"), "{name}");
        }
        assert!(updater.get("allowDowngrades").is_none());
        for address in [LATEST, BETA] {
            assert!(address.starts_with("https://seuraphotos.app/updates/"));
        }
    }

    #[test]
    fn only_seuras_own_installers_are_deleted_from_the_temporary_folder() {
        let temp = tempfile::tempdir().unwrap();
        let make = |folder: &str, files: &[&str]| {
            let folder = temp.path().join(folder);
            fs::create_dir(&folder).unwrap();
            for file in files {
                fs::write(folder.join(file), b"x").unwrap();
            }
            folder
        };
        let ours = [
            make(
                "Seura Photos-0.6.1-updater-AbC123",
                &["Seura Photos-0.6.1-installer.exe"],
            ),
            make(
                "Seura Photos-1.0.0-beta.1-updater-x9Y8z7",
                &["Seura Photos-1.0.0-beta.1-installer.exe"],
            ),
        ];
        let others = [
            // Something else is in it.
            make(
                "Seura Photos-0.6.2-updater-AbC123",
                &["Seura Photos-0.6.2-installer.exe", "notes.txt"],
            ),
            make("Seura Photos-0.6.3-updater-AbC123", &["IMG_1.jpg"]),
            // Another version's name, another app, and other names.
            make(
                "Seura Photos-0.6.4-updater-AbC123",
                &["Seura Photos-0.6.1-installer.exe"],
            ),
            make(
                "Other App-0.6.1-updater-AbC123",
                &["Other App-0.6.1-installer.exe"],
            ),
            make("Seura Photos", &["Seura Photos-0.6.1-installer.exe"]),
            make("Seura Photos-trip-updater-AbC123", &["a.exe"]),
            make("Seura Photos-0.6.5-updater-AbC123", &[]),
        ];
        let beside = temp.path().join("Seura Photos-0.6.1-installer.exe");
        fs::write(&beside, b"x").unwrap();

        remove_leftovers(temp.path());
        for folder in ours {
            assert!(!folder.exists(), "{}", folder.display());
        }
        for path in others.iter().chain([&beside]) {
            assert!(path.exists(), "{}", path.display());
        }
        assert_eq!(fs::read_dir(&others[0]).unwrap().count(), 2);
    }
}
