//! Updates (SET-4): checking the website for a newer version, and, when the
//! user asks, downloading, verifying and installing it. Tauri's updater does
//! the work, from Rust: the UI gets only Seura's own commands.
//!
//! - A check is one request to a fixed address. It says nothing about the
//!   user, the computer or the version, and carries no identifier (rule 6).
//! - The download stays in memory until its signature has been verified with
//!   the public key in `tauri.conf.json`, which also covers its version. On
//!   Windows the installer is then written to the temporary folder and run.
//! - Nothing restarts until the user says so, and whatever edit is waiting
//!   is saved first (EDT-11). If it can't be, Seura doesn't restart.

#[cfg(any(target_os = "windows", test))]
use std::fs;
#[cfg(any(target_os = "windows", test))]
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use seura_library::{Settings, UpdateNotNow};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Error, Update, UpdaterExt};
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

/// How long Not now hides a version (SET-4).
const NOT_NOW_FOR: time::Duration = time::Duration::days(7);
/// How long restarting waits for the UI to save. Unlike a quit, it then
/// doesn't go ahead.
const SAVE_LIMIT: Duration = Duration::from_secs(10);

/// What the UI shows about updates: one state for the Library's notice and
/// Settings, which is a window of its own on macOS.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// When a check last got an answer, as RFC 3339 in UTC.
    pub last_checked: Option<String>,
    pub checking: bool,
    /// Why the last Check now failed. A check at launch says nothing.
    pub check_problem: Option<UpdateProblem>,
    /// A check since Seura started found nothing newer.
    pub up_to_date: bool,
    /// The newer version found.
    pub version: Option<String>,
    pub step: UpdateStep,
    /// The user chose Not now or Later: only Settings offers it.
    pub hidden: bool,
    /// What Restart now has to wait for.
    pub busy: Option<UpdateBusy>,
}

/// How far the update found has got.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateStep {
    #[default]
    Available,
    /// In percent; none if the server didn't say how big it is.
    Downloading {
        percent: Option<u8>,
    },
    /// Downloaded and verified. `unsaved` if restarting stopped because an
    /// edit couldn't be saved.
    Ready {
        unsaved: bool,
    },
    /// Saving what's waiting, then installing.
    Restarting,
    DownloadFailed {
        problem: UpdateProblem,
    },
    InstallFailed {
        problem: UpdateProblem,
    },
}

/// Why something about an update failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateProblem {
    /// The website's name couldn't be looked up.
    Offline,
    /// No answer, or it stopped part way.
    NoAnswer,
    /// An answer Seura can't use.
    BadAnswer,
    /// The download isn't signed as it should be.
    Unverified,
    Other {
        reason: String,
    },
}

/// What's under way, the first that applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateBusy {
    Review,
    Export,
    Batch,
}

/// The status changed.
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChanged {
    pub status: UpdateStatus,
}

/// Restart now was chosen: the UI saves what's waiting and answers with
/// `update_saved`.
#[derive(Clone, Debug, Serialize, Type, Event)]
pub struct UpdateSaveRequested;

#[derive(Default)]
pub struct Updates {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    update: Option<Update>,
    step: UpdateStep,
    /// The package, once verified.
    package: Option<Vec<u8>>,
    checking: bool,
    /// The user asked for the check under way.
    asked: bool,
    check_problem: Option<UpdateProblem>,
    up_to_date: bool,
    /// Later: hidden until the next launch.
    later: bool,
    /// Goes up when a download starts or is cancelled, so an old one knows
    /// it isn't wanted.
    download: u64,
    /// Stops the download under way.
    stop: Option<Box<dyn Fn() + Send>>,
    /// Where the UI's answer to [`UpdateSaveRequested`] goes.
    saved: Option<Sender<bool>>,
    reviewing: bool,
    exports: u32,
    batches: u32,
}

impl State {
    fn busy(&self) -> Option<UpdateBusy> {
        if self.reviewing {
            Some(UpdateBusy::Review)
        } else if self.exports > 0 {
            Some(UpdateBusy::Export)
        } else if self.batches > 0 {
            Some(UpdateBusy::Batch)
        } else {
            None
        }
    }

    /// Whether the update found is on its way, so a check leaves it alone.
    fn under_way(&self) -> bool {
        matches!(
            self.step,
            UpdateStep::Downloading { .. } | UpdateStep::Ready { .. } | UpdateStep::Restarting
        )
    }
}

fn lock<R: Runtime>(app: &AppHandle<R>) -> MutexGuard<'_, State> {
    app.state::<Updates>()
        .inner()
        .state
        .lock()
        .expect("updates lock")
}

/// While it lives, something is under way that a restart would interrupt.
pub struct UnderWay<R: Runtime> {
    app: AppHandle<R>,
    export: bool,
}

pub fn export_under_way<R: Runtime>(app: &AppHandle<R>) -> UnderWay<R> {
    UnderWay::new(app, true)
}

pub fn batch_under_way<R: Runtime>(app: &AppHandle<R>) -> UnderWay<R> {
    UnderWay::new(app, false)
}

impl<R: Runtime> UnderWay<R> {
    fn new(app: &AppHandle<R>, export: bool) -> Self {
        let this = Self {
            app: app.clone(),
            export,
        };
        this.count(1);
        this
    }

    fn count(&self, by: i32) {
        let tell = {
            let mut state = lock(&self.app);
            let before = state.busy();
            let count = if self.export {
                &mut state.exports
            } else {
                &mut state.batches
            };
            *count = count.saturating_add_signed(by);
            before != state.busy() && state.update.is_some()
        };
        if tell {
            changed(&self.app);
        }
    }
}

impl<R: Runtime> Drop for UnderWay<R> {
    fn drop(&mut self) {
        self.count(-1);
    }
}

/// The UI says a review began or ended.
pub fn reviewing<R: Runtime>(app: &AppHandle<R>, on: bool) {
    lock(app).reviewing = on;
    changed(app);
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
                // One being put in place now has just been written there.
                if lock(&app).step != UpdateStep::Restarting {
                    remove_leftovers(&std::env::temp_dir());
                }
            });
        }
        let wanted = {
            let settings = app.state::<AppSettings>();
            let file = settings.0.lock().expect("settings lock");
            file.settings.check_for_updates
                && (file.settings.update_unfinished
                    || is_due(
                        file.settings.last_update_check.as_deref(),
                        OffsetDateTime::now_utc(),
                    ))
        };
        let quiet = cfg!(debug_assertions) && development_switch(MANIFEST_SWITCH).is_none();
        if wanted && !quiet && !crate::measure::active() {
            tauri::async_runtime::block_on(check(&app, false));
        }
    });
}

/// Whether Not now still hides `version`: for a week, and not if the clock
/// was wrong when it was chosen.
fn is_put_off(not_now: Option<&UpdateNotNow>, version: &str, now: OffsetDateTime) -> bool {
    not_now.is_some_and(|not_now| {
        not_now.version == version
            && OffsetDateTime::parse(&not_now.at, &Rfc3339)
                .is_ok_and(|at| at <= now && now - at < NOT_NOW_FOR)
    })
}

/// Asks the website whether there's a newer version. `asked` by the user,
/// it says why it failed. One check at a time.
pub async fn check<R: Runtime>(app: &AppHandle<R>, asked: bool) {
    {
        let mut state = lock(app);
        state.asked |= asked;
        if state.checking {
            return;
        }
        state.checking = true;
        state.check_problem = None;
    }
    changed(app);
    let found = ask(app).await;
    let answered = found.is_ok();
    {
        let mut state = lock(app);
        state.checking = false;
        let asked = std::mem::take(&mut state.asked);
        match found {
            Ok(found) => {
                state.up_to_date = found.is_none();
                // One on its way stays the one shown.
                if !state.under_way() {
                    state.update = found;
                    state.step = UpdateStep::Available;
                }
            }
            Err(error) => {
                eprintln!("Checking for updates failed: {error}");
                if asked {
                    state.check_problem = Some(problem(&error));
                }
            }
        }
    }
    if answered {
        let ready = lock(app).package.is_some();
        change_settings(app, |settings| {
            settings.last_update_check = now_text();
            settings.update_unfinished = ready;
        });
    }
    changed(app);
}

async fn ask<R: Runtime>(app: &AppHandle<R>) -> Result<Option<Update>, Error> {
    let version = app.package_info().version.to_string();
    let manifest =
        development_switch(MANIFEST_SWITCH).unwrap_or_else(|| manifest_for(&version).to_string());
    let handle = app.clone();
    let mut updater = app
        .updater_builder()
        .endpoints(vec![manifest.parse()?])?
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
    updater.build()?.check().await
}

/// What to say about `error`.
fn problem(error: &Error) -> UpdateProblem {
    match error {
        Error::Reqwest(error) => {
            // The library that looks up names says so only in its text.
            let mut source = std::error::Error::source(error);
            while let Some(cause) = source {
                if cause.to_string().contains("dns error") {
                    return UpdateProblem::Offline;
                }
                source = cause.source();
            }
            if error.is_decode() && !error.is_body() && !error.is_timeout() {
                UpdateProblem::BadAnswer
            } else {
                UpdateProblem::NoAnswer
            }
        }
        Error::Network(_)
        | Error::ReleaseNotFound
        | Error::Serialization(_)
        | Error::Semver(_)
        | Error::TargetNotFound(_)
        | Error::TargetsNotFound(_) => UpdateProblem::BadAnswer,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => UpdateProblem::Unverified,
        other => UpdateProblem::Other {
            reason: other.to_string(),
        },
    }
}

fn now_text() -> Option<String> {
    let now = OffsetDateTime::now_utc().replace_nanosecond(0).ok()?;
    now.format(&Rfc3339).ok()
}

/// Changes what's remembered about updates. Not saved, it only means being
/// asked, or checking, once more.
fn change_settings<R: Runtime>(app: &AppHandle<R>, change: impl FnOnce(&mut Settings)) {
    let settings = app.state::<AppSettings>();
    let mut file = settings.0.lock().expect("settings lock");
    change(&mut file.settings);
    let _ = file.save();
}

pub fn status<R: Runtime>(app: &AppHandle<R>) -> UpdateStatus {
    let (last_checked, not_now) = {
        let settings = app.state::<AppSettings>();
        let file = settings.0.lock().expect("settings lock");
        (
            file.settings.last_update_check.clone(),
            file.settings.update_not_now.clone(),
        )
    };
    let state = lock(app);
    let version = state.update.as_ref().map(|update| update.version.clone());
    let put_off = !state.under_way()
        && version.as_deref().is_some_and(|version| {
            is_put_off(not_now.as_ref(), version, OffsetDateTime::now_utc())
        });
    UpdateStatus {
        last_checked,
        checking: state.checking,
        check_problem: state.check_problem.clone(),
        up_to_date: state.up_to_date,
        version,
        step: state.step.clone(),
        hidden: state.later || put_off,
        busy: state.busy(),
    }
}

/// Tells both windows.
fn changed<R: Runtime>(app: &AppHandle<R>) {
    let status = status(app);
    let _ = UpdateChanged { status }.emit(app);
}

/// Not now, or Later once it's ready. Settings still offers it.
pub fn put_off<R: Runtime>(app: &AppHandle<R>) {
    let version = {
        let mut state = lock(app);
        if state.under_way() {
            state.later = true;
            None
        } else {
            state.update.as_ref().map(|update| update.version.clone())
        }
    };
    if let (Some(version), Some(at)) = (version, now_text()) {
        change_settings(app, |settings| {
            settings.update_not_now = Some(UpdateNotNow { version, at });
        });
    }
    changed(app);
}

/// Downloads the update found and verifies it, in the background. Nothing
/// is written to disk, and nothing restarts.
pub async fn install<R: Runtime>(app: &AppHandle<R>) {
    let (update, download) = {
        let mut state = lock(app);
        let Some(update) = state.update.clone().filter(|_| !state.under_way()) else {
            return;
        };
        state.step = UpdateStep::Downloading { percent: None };
        state.download += 1;
        (update, state.download)
    };
    changed(app);
    let task = {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let mut arrived = 0;
            let progress = |chunk: usize, total| {
                arrived += chunk as u64;
                let step = UpdateStep::Downloading {
                    percent: percent(arrived, total),
                };
                {
                    let mut state = lock(&app);
                    if state.download != download || state.step == step {
                        return;
                    }
                    state.step = step;
                }
                changed(&app);
            };
            update.download(progress, || {}).await
        })
    };
    let stop = task.inner().abort_handle();
    {
        let mut state = lock(app);
        if state.download == download {
            state.stop = Some(Box::new(move || stop.abort()));
        } else {
            stop.abort();
        }
    }
    // Stopped, the task ends with an error of its own.
    let Ok(result) = task.await else { return };
    let ready = result.is_ok();
    {
        let mut state = lock(app);
        if state.download != download {
            return;
        }
        state.stop = None;
        state.step = match result {
            Ok(package) => {
                state.package = Some(package);
                UpdateStep::Ready { unsaved: false }
            }
            Err(error) => {
                eprintln!("Downloading the update failed: {error}");
                UpdateStep::DownloadFailed {
                    problem: problem(&error),
                }
            }
        };
    }
    if ready {
        // Until it's installed, the next launch offers it again.
        change_settings(app, |settings| settings.update_unfinished = true);
    }
    changed(app);
}

/// Stops a download, and goes back to offering the update.
pub fn cancel<R: Runtime>(app: &AppHandle<R>) {
    {
        let mut state = lock(app);
        if !matches!(state.step, UpdateStep::Downloading { .. }) {
            return;
        }
        state.download += 1;
        if let Some(stop) = state.stop.take() {
            stop();
        }
        state.step = UpdateStep::Available;
    }
    changed(app);
}

/// Restart now: once the UI has saved what's waiting, installs the update
/// and starts the new version. Refused while something is under way.
pub fn restart<R: Runtime>(app: &AppHandle<R>) {
    let saved = {
        let mut state = lock(app);
        if !matches!(state.step, UpdateStep::Ready { .. }) || state.busy().is_some() {
            return;
        }
        let (answer, saved) = channel();
        state.saved = Some(answer);
        state.step = UpdateStep::Restarting;
        saved
    };
    changed(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = UpdateSaveRequested.emit(&app);
        let saved = saved.recv_timeout(SAVE_LIMIT).unwrap_or(false);
        let ready = {
            let mut state = lock(&app);
            state.saved = None;
            // Something may have started meanwhile.
            if saved && state.busy().is_none() {
                state.update.clone().zip(state.package.take())
            } else {
                state.step = UpdateStep::Ready { unsaved: !saved };
                None
            }
        };
        if let Some((update, package)) = ready {
            put_in_place(&app, &update, &package);
        }
        changed(&app);
    });
}

/// The UI's answer to [`UpdateSaveRequested`].
pub fn saved<R: Runtime>(app: &AppHandle<R>, saved: bool) {
    if let Some(answer) = lock(app).saved.take() {
        let _ = answer.send(saved);
    }
}

/// Installs the verified update. On Windows this ends the program, and the
/// installer starts the new version; on macOS the app is replaced, and then
/// starts again. If it can't be, Seura carries on.
fn put_in_place<R: Runtime>(app: &AppHandle<R>, update: &Update, package: &[u8]) {
    change_settings(app, |settings| settings.update_unfinished = false);
    match update.install(package) {
        #[cfg(target_os = "macos")]
        Ok(()) => crate::quitting::restart(app),
        // The program has ended by now.
        #[cfg(not(target_os = "macos"))]
        Ok(()) => {}
        Err(error) => {
            eprintln!("Installing the update failed: {error}");
            change_settings(app, |settings| settings.update_unfinished = true);
            lock(app).step = UpdateStep::InstallFailed {
                problem: problem(&error),
            };
        }
    }
}

/// The release notes of the version found, from the version alone, so the
/// manifest can't send anyone elsewhere.
pub fn release_notes<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    let state = lock(app);
    Some(release_address(&state.update.as_ref()?.version))
}

fn release_address(version: &str) -> String {
    format!("https://github.com/seura-photos/seura/releases/tag/v{version}")
}

fn percent(arrived: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|total| *total > 0)?;
    Some((arrived.min(total) * 100 / total) as u8)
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
    fn not_now_hides_one_version_for_a_week_set_4() {
        let now = OffsetDateTime::parse("2026-12-25T12:00:00Z", &Rfc3339).unwrap();
        let put_off = |version: &str, at: &str| {
            let not_now = UpdateNotNow {
                version: version.into(),
                at: at.into(),
            };
            is_put_off(Some(&not_now), "0.6.1", now)
        };
        assert!(put_off("0.6.1", "2026-12-25T11:59:00Z"));
        assert!(put_off("0.6.1", "2026-12-18T12:00:01Z"));
        assert!(!put_off("0.6.1", "2026-12-18T12:00:00Z"));
        // A newer version is offered at once.
        assert!(!put_off("0.6.0", "2026-12-25T11:59:00Z"));
        // A clock that was wrong, or text that isn't a time.
        assert!(!put_off("0.6.1", "2030-01-01T00:00:00Z"));
        assert!(!put_off("0.6.1", "yesterday"));
        assert!(!is_put_off(None, "0.6.1", now));
    }

    #[test]
    fn failures_are_told_apart_set_4() {
        let unverified = Error::SignedVersionMismatch {
            signed: "0.6.0".into(),
            announced: "0.6.1".into(),
        };
        assert_eq!(problem(&unverified), UpdateProblem::Unverified);
        assert_eq!(
            problem(&Error::MissingSignedVersion),
            UpdateProblem::Unverified
        );
        assert_eq!(problem(&Error::ReleaseNotFound), UpdateProblem::BadAnswer);
        assert_eq!(
            problem(&Error::Network("404".into())),
            UpdateProblem::BadAnswer
        );
        let full = std::io::Error::other("the disk is full");
        assert_eq!(
            problem(&Error::Io(full)),
            UpdateProblem::Other {
                reason: "the disk is full".into()
            }
        );
    }

    #[test]
    fn a_review_or_a_batch_holds_up_a_restart_set_4() {
        let mut state = State::default();
        assert_eq!(state.busy(), None);
        state.batches = 1;
        assert_eq!(state.busy(), Some(UpdateBusy::Batch));
        state.exports = 1;
        assert_eq!(state.busy(), Some(UpdateBusy::Export));
        state.reviewing = true;
        assert_eq!(state.busy(), Some(UpdateBusy::Review));
    }

    #[test]
    fn release_notes_come_from_the_version_alone_set_4() {
        assert_eq!(
            release_address("0.6.1"),
            "https://github.com/seura-photos/seura/releases/tag/v0.6.1"
        );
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
