//! Clean up for the Windows uninstaller (CLN-5): the installed app, run
//! without a window before it's removed. It counts what would go, or
//! removes what was chosen, as Clean up does for the whole library, and
//! writes the outcome to a report the uninstaller reads and shows.
//!
//! `seura-photos --uninstalling <report> count`
//! `seura-photos --uninstalling <report> remove [edit-files] [cache]
//! [own-files] [anyway]`
//!
//! `remove` always removes what isn't the user's (decision 0013), whatever
//! was chosen. `anyway` is for when the user uninstalls though a clean-up
//! failed: what can go does.
//!
//! The report is a new file in the uninstaller's own temporary folder, which
//! the uninstaller deletes: an INI file in UTF-16, which is what it can read
//! with any language's text.
//!
//! The app must not be running when something is removed: the uninstaller
//! closes it first. Unlike the app, this saves nothing: not the settings,
//! nor the index it reads. The rest is the same code, so the same rules
//! hold: photos are never touched, edit files and Seura's own files go to
//! the Recycle Bin, and what can't go there is left (CLN-4).

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{RwLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use seura_library::{CleanupPreview, CleanupScope, Index, Settings, SettingsFile};
use tauri::Manager;

use crate::cleanup::{CleanupChoices, CleanupDone};
use crate::messages::{FluentValue, t, t_with};
use crate::settings_page::cache_entries_size;
use crate::{cache, cleanup, library, locale, locations, shader_cache};

/// The first argument, which nothing else starts the app with.
const SWITCH: &str = "--uninstalling";

/// How long counting may take: the page then goes on without the numbers,
/// and this program must not still be running when it's to be removed.
const COUNTING: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Count,
    Remove(Chosen),
}

/// What to remove, and whether to go on past what can't be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Chosen {
    choices: CleanupChoices,
    anyway: bool,
}

/// What the arguments ask for, and the report to write: `None` when they
/// aren't for the uninstaller, and an error for anything not understood, so
/// nothing is removed on a guess.
fn request(args: &[OsString]) -> Option<Result<(&OsStr, Request), String>> {
    let (first, rest) = args.split_first()?;
    if first != SWITCH {
        return None;
    }
    let Some((report, words)) = rest.split_first() else {
        return Some(Err("expected a report to write".into()));
    };
    let words: Vec<_> = words.iter().map(|word| word.to_string_lossy()).collect();
    let words: Vec<&str> = words.iter().map(|word| &**word).collect();
    let request = match words.split_first() {
        Some((&"count", [])) => Request::Count,
        Some((&"remove", chosen)) => {
            let mut ask = Chosen::default();
            for word in chosen {
                match *word {
                    "edit-files" => ask.choices.edit_files = true,
                    "cache" => ask.choices.cache = true,
                    "own-files" => ask.choices.everything = true,
                    "anyway" => ask.anyway = true,
                    other => return Some(Err(format!("unknown choice: {other}"))),
                }
            }
            Request::Remove(ask)
        }
        _ => return Some(Err("expected count, or remove and what to remove".into())),
    };
    Some(Ok((report, request)))
}

/// Does what the arguments ask for, if they're the uninstaller's, and
/// returns the program's exit code: 0 when it ran, whatever was left, and 2
/// when it couldn't. `None` starts the app as usual.
pub fn run(args: &[OsString]) -> Option<i32> {
    let result = request(args)?.and_then(|(report, request)| {
        // First, so nothing is removed that couldn't be reported. Only ever
        // a new file: nothing is written over.
        let mut report = File::create_new(report).map_err(|error| error.to_string())?;
        let lines = answer(request)?;
        report
            .write_all(&ini(&lines))
            .map_err(|error| error.to_string())
    });
    Some(match result {
        Ok(()) => 0,
        Err(problem) => {
            // Seen only when run by hand; the uninstaller finds no answer
            // in the report.
            eprintln!("{problem}");
            2
        }
    })
}

fn answer(request: Request) -> Result<Lines, String> {
    // Only for the folders Tauri knows; no window is made, and the app's
    // setup doesn't run.
    let app = tauri::Builder::default()
        .build(crate::context())
        .map_err(|error| error.to_string())?;
    let seura = locations::seura_folder(app.handle()).map_err(|error| error.to_string())?;
    let trash_all = &seura_library::move_all_to_trash;
    match request {
        Request::Count => Ok(count(&seura, COUNTING).lines()),
        Request::Remove(chosen) => {
            let removed = remove(&seura, chosen, trash_all);
            if removed.problems.is_empty() || chosen.anyway {
                remove_system_s(app.handle(), trash_all);
            }
            Ok(removed.lines())
        }
    }
}

/// Removes what the system kept about Seura (decision 0013): Direct3D's
/// shader cache, an update installer left in the temporary folder, and the hidden folders Seura never writes to, which go to
/// the Recycle Bin since whatever is in them is unexpected. None of it is
/// the user's, so what can't go is left without a word.
fn remove_system_s(app: &tauri::AppHandle, trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>) {
    crate::updates::remove_leftovers(&std::env::temp_dir());
    let paths = app.path();
    if let (Ok(local), Ok(program)) = (paths.local_data_dir(), std::env::current_exe()) {
        shader_cache::remove(&local.join("D3DSCache"), &program);
    }
    let hidden: Vec<PathBuf> = [paths.app_data_dir(), paths.app_local_data_dir()]
        .into_iter()
        .flatten()
        .filter(|folder| folder.is_dir())
        .collect();
    if !hidden.is_empty() {
        let _ = trash_all(&hidden);
    }
}

/// Seura's folder as the uninstaller finds it, read once and never saved.
struct Found {
    settings: Settings,
    cache: PathBuf,
    /// Why the settings can't be read, so the library isn't known.
    problem: Option<String>,
}

impl Found {
    fn read(seura: &Path) -> Found {
        let (settings, problem) = match SettingsFile::load(seura) {
            Ok(file) => (file.map(|file| file.settings).unwrap_or_default(), None),
            Err(error) => (Settings::default(), Some(error.to_string())),
        };
        Found {
            cache: locations::cache_folder(seura, &settings),
            settings,
            problem,
        }
    }

    /// The library as it is on disk now. The saved index comes first, for
    /// what's on drives that aren't connected.
    fn index(&self) -> RwLock<Index> {
        let mut index = library::saved_index(&self.cache, &self.settings.library_folders).0;
        for root in index.roots().to_vec() {
            index.scan(&root);
        }
        RwLock::new(index)
    }
}

/// What `count` found out in time.
#[derive(Default)]
struct Counted {
    preview: Option<CleanupPreview>,
    /// In bytes.
    cache: Option<u64>,
}

/// Counts for no longer than `limit`. What isn't finished by then is left
/// to end with the program; it only reads.
fn count(seura: &Path, limit: Duration) -> Counted {
    let until = Instant::now() + limit;
    let found = Found::read(seura);
    let (send_size, size) = mpsc::channel();
    let (send_preview, preview) = mpsc::channel();
    let cache = found.cache.clone();
    thread::spawn(move || send_size.send(cache_entries_size(&cache)));
    if found.problem.is_none() {
        thread::spawn(move || {
            let preview = Index::cleanup_preview(&found.index(), &CleanupScope::Library);
            send_preview.send(preview)
        });
    } else {
        // Nothing will come, so nothing waits for it.
        drop(send_preview);
    }
    let left = || until.saturating_duration_since(Instant::now());
    Counted {
        preview: preview.recv_timeout(left()).ok(),
        cache: size.recv_timeout(left()).ok(),
    }
}

/// What `remove` did.
#[derive(Default)]
struct Removed {
    done: CleanupDone,
    /// Why what was chosen couldn't be removed, if it couldn't.
    problems: Vec<String>,
}

/// Removes what was chosen, and the web view's data in any case (decision
/// 0013). The edit files go first, since the settings say where they are,
/// and if they can't go, the rest stays too, so the user can try again:
/// unless `anyway`. Those left for a known reason, such as a drive that
/// isn't connected, aren't a failure (CLN-5).
fn remove(
    seura: &Path,
    Chosen { choices, anyway }: Chosen,
    trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>,
) -> Removed {
    let found = Found::read(seura);
    let leftovers = &found.settings.leftover_caches;
    let mut removed = Removed::default();
    let chosen = choices.edit_files || choices.cache || choices.everything;
    if let Some(reason) = found.problem.as_deref().filter(|_| chosen) {
        removed.problem("uninstall-problem-settings", reason, 1);
        if choices.edit_files && !anyway {
            return removed;
        }
    }
    if choices.edit_files {
        let report = Index::clean_up(&found.index(), &CleanupScope::Library, trash_all);
        removed.done = CleanupDone::of(&report);
        let done = &removed.done;
        if done.failed > 0 {
            let (count, reason) = (done.failed, done.failed_reason.clone());
            let reason = reason.unwrap_or_else(|| t("uninstall-problem-unknown"));
            removed.problem("uninstall-problem-edit-files", &reason, count);
            if !anyway {
                return removed;
            }
        }
    }
    let mut clear = choices.cache;
    if choices.everything {
        // As in a reset: if these can't go, the cache stays with them.
        match cleanup::trash_own_files(seura, trash_all) {
            Ok(()) => clear = true,
            Err(reason) => {
                removed.problem("uninstall-problem-own-files", &reason, 1);
                clear = clear && anyway;
            }
        }
    }
    if clear {
        if let Err(reason) = cache::remove_when_closed(seura, &found.cache, leftovers) {
            removed.problem("uninstall-problem-cache", &reason, 1);
        }
    } else {
        // Not the user's, so what can't go is left without a word.
        let _ = cache::remove_web_views(seura, &found.cache, leftovers);
    }
    if choices.everything {
        cleanup::remove_empty_folder(seura);
    }
    removed
}

/// The report: names, and text the uninstaller shows as it is.
type Lines = Vec<(&'static str, String)>;

fn counted(id: &str, count: usize) -> String {
    t_with(id, &[("count", FluentValue::from(count as u32))])
}

impl Counted {
    /// `edit-files` is how many would go, and there only if they were
    /// counted; `going`, `orphans`, and `not-connected` are what the page
    /// says about them.
    fn lines(self) -> Lines {
        let mut lines = Vec::new();
        if let Some(bytes) = self.cache {
            lines.push(("cache-size", size(bytes, &locale::decimal_separator())));
        }
        let Some(preview) = self.preview else {
            return lines;
        };
        let (go, away) = (preview.edit_files, preview.not_connected);
        lines.push(("edit-files", go.to_string()));
        if go > 0 {
            let mut going = counted("uninstall-edit-files-go", go);
            if preview.photos_losing > 0 {
                let losing = counted("uninstall-photos-losing", preview.photos_losing);
                going = format!("{losing} {going}");
            }
            lines.push(("going", going));
        } else if away == 0 {
            lines.push(("going", t("uninstall-no-edit-files")));
        }
        if preview.orphans > 0 {
            lines.push(("orphans", counted("uninstall-orphans-go", preview.orphans)));
        }
        if away > 0 {
            let id = if go > 0 {
                "uninstall-not-connected-stay"
            } else {
                "uninstall-only-not-connected-stay"
            };
            lines.push(("not-connected", counted(id, away)));
        }
        lines
    }
}

impl Removed {
    fn problem(&mut self, id: &str, reason: &str, count: u32) {
        let reason = reason.trim_end().trim_end_matches('.');
        self.problems.push(t_with(
            id,
            &[
                ("count", FluentValue::from(count)),
                ("reason", FluentValue::from(reason)),
            ],
        ));
    }

    /// `problem` is there if something chosen couldn't be removed; the
    /// others are the reasons edit files were left.
    fn lines(self) -> Lines {
        let done = self.done;
        let mut lines = Vec::new();
        if !self.problems.is_empty() {
            lines.push(("problem", self.problems.join("; ")));
        }
        for (name, id, count) in [
            ("read-only", "uninstall-read-only", done.read_only),
            ("no-trash", "uninstall-no-trash", done.no_trash),
            (
                "not-connected",
                "uninstall-not-connected",
                done.not_connected,
            ),
            ("failed", "uninstall-failed", done.failed),
        ] {
            if count > 0 {
                lines.push((name, counted(id, count as usize)));
            }
        }
        lines
    }
}

/// A size as the UI writes it (`formatBytes`): "1.2 GB", in decimal units,
/// with the region's decimal separator (ACC-6).
fn size(bytes: u64, separator: &str) -> String {
    if bytes < 1000 {
        return counted("size-bytes", bytes as usize);
    }
    let units = ["size-kb", "size-mb", "size-gb", "size-tb"];
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = if value >= 100.0 { 0 } else { 1 };
    let text = format!("{value:.digits$}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    let text = text.replace('.', separator);
    t_with(units[unit], &[("size", FluentValue::from(text))])
}

/// The report's bytes: one section, and `finished` last, which says that
/// the rest is there.
fn ini(lines: &Lines) -> Vec<u8> {
    let mut text = String::from("\u{feff}[seura]\r\n");
    for (name, value) in lines {
        // One line each, whatever the system's message holds.
        let value = value.replace(['\r', '\n'], " ");
        text += &format!("{name}={value}\r\n");
    }
    text += "finished=yes\r\n";
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use super::*;

    /// Enough to be taken for a photo: the scan looks at the first bytes.
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0 a photo";
    const EDITED: &str = r#"{"format":"seura-edit","version":"1.0","rating":4}"#;

    fn choose(edit_files: bool, cache: bool, everything: bool) -> Chosen {
        Chosen {
            choices: CleanupChoices {
                edit_files,
                cache,
                everything,
            },
            anyway: false,
        }
    }

    /// Long enough for a test's few files on a busy computer.
    const LIMIT: Duration = Duration::from_secs(60);

    /// The report, read back as the uninstaller does.
    fn line(lines: &Lines, name: &str) -> Option<String> {
        let found = lines.iter().find(|(key, _)| *key == name);
        found.map(|(_, value)| value.clone())
    }

    /// A home folder with a library of two photos, one with an edit file,
    /// an edit file whose photo is gone, and Seura's folder.
    struct Home {
        folder: tempfile::TempDir,
        trashed: RefCell<Vec<String>>,
    }

    impl Home {
        fn new() -> Home {
            let home = Home {
                folder: tempfile::tempdir().unwrap(),
                trashed: RefCell::default(),
            };
            for name in ["a.jpg", "b.jpg"] {
                home.write(&format!("Photos/Trip/{name}"), JPEG);
            }
            home.write("Photos/Trip/a.jpg.seura.json", EDITED.as_bytes());
            home.write("Photos/Old/gone.jpg.seura.json", EDITED.as_bytes());
            home.write("Photos/Trip/notes.json", b"theirs");
            home.write("Seura Photos/Presets/Warm.json", b"preset");
            home.write("Seura Photos/marks.json", b"[]");
            let cache = "Seura Photos/Seura Photos Cache";
            home.write(&format!("{cache}/thumbs/ab/one.webp"), b"thumb");
            home.write(&format!("{cache}/WebView/EBWebView/Local State"), b"{}");
            home.settings(&home.path("Photos"));
            home
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            let path = self.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn settings(&self, folder: &Path) {
            let settings = Settings {
                library_folders: vec![folder.to_path_buf()],
                ..Settings::default()
            };
            SettingsFile::new(&self.path("Seura Photos"), settings)
                .save()
                .unwrap();
        }

        /// Every file, by its path in the home folder.
        fn files(&self) -> Vec<String> {
            let mut files = Vec::new();
            let mut pending = vec![self.folder.path().to_path_buf()];
            while let Some(folder) = pending.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        pending.push(path);
                    } else {
                        let name = path.strip_prefix(self.folder.path()).unwrap();
                        files.push(name.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
            files.sort();
            files
        }

        /// Removes the choices, with a stand-in for the Recycle Bin that
        /// notes what it's given.
        fn remove(&self, edit_files: bool, cache: bool, everything: bool) -> Removed {
            let chosen = choose(edit_files, cache, everything);
            remove(&self.path("Seura Photos"), chosen, &|paths| {
                for path in paths {
                    let name = path.file_name().unwrap().to_string_lossy();
                    self.trashed.borrow_mut().push(name.into_owned());
                    if path.is_dir() {
                        fs::remove_dir_all(path)?;
                    } else {
                        fs::remove_file(path)?;
                    }
                }
                Ok(())
            })
        }

        fn trashed(&self) -> Vec<String> {
            let mut trashed = self.trashed.take();
            trashed.sort();
            trashed
        }
    }

    const PHOTOS: [&str; 3] = [
        "Photos/Trip/a.jpg",
        "Photos/Trip/b.jpg",
        "Photos/Trip/notes.json",
    ];

    fn with(more: &[&str]) -> Vec<String> {
        let mut files: Vec<String> = PHOTOS.iter().chain(more).map(|f| f.to_string()).collect();
        files.sort();
        files
    }

    const EDIT_FILES: [&str; 2] = [
        "Photos/Old/gone.jpg.seura.json",
        "Photos/Trip/a.jpg.seura.json",
    ];
    const OWN: [&str; 3] = [
        "Seura Photos/Presets/Warm.json",
        "Seura Photos/marks.json",
        "Seura Photos/settings.json",
    ];

    #[test]
    fn only_the_uninstaller_s_arguments_are_understood() {
        let args = |words: &[&str]| -> Vec<OsString> { words.iter().map(OsString::from).collect() };
        // The app starts as usual.
        for others in [&[][..], &["photo.jpg"], &["count"]] {
            assert_eq!(request(&args(others)), None);
        }
        let report = OsStr::new("r.ini");
        assert_eq!(
            request(&args(&[SWITCH, "r.ini", "count"])),
            Some(Ok((report, Request::Count)))
        );
        assert_eq!(
            request(&args(&[SWITCH, "r.ini", "remove", "cache", "edit-files"])),
            Some(Ok((report, Request::Remove(choose(true, true, false)))))
        );
        // Only what's always removed.
        assert_eq!(
            request(&args(&[SWITCH, "r.ini", "remove"])),
            Some(Ok((report, Request::Remove(Chosen::default()))))
        );
        for wrong in [
            &[SWITCH][..],
            &[SWITCH, "r.ini"],
            &[SWITCH, "r.ini", "count", "cache"],
            &[SWITCH, "r.ini", "remove", "cache", "everything"],
            &[SWITCH, "r.ini", "cache"],
        ] {
            assert!(matches!(request(&args(wrong)), Some(Err(_))), "{wrong:?}");
        }
    }

    #[test]
    fn a_file_that_exists_is_never_written_over() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jpg");
        fs::write(&file, JPEG).unwrap();
        let args = [SWITCH.into(), file.clone().into(), "remove".into()];
        assert_eq!(run(&args), Some(2));
        assert_eq!(fs::read(&file).unwrap(), JPEG);
    }

    #[test]
    fn counting_changes_nothing_cln_3() {
        let home = Home::new();
        let before = home.files();
        let counted = count(&home.path("Seura Photos"), LIMIT);
        assert!(counted.cache.unwrap() > 0);
        let lines = counted.lines();
        assert_eq!(line(&lines, "edit-files").unwrap(), "2");
        assert_eq!(
            line(&lines, "going").unwrap(),
            "1 photo will lose its edits, tags, or rating. 2 edit files go to the Recycle Bin."
        );
        assert_eq!(
            line(&lines, "orphans").unwrap(),
            "1 of them is for a photo that was moved, renamed, or deleted."
        );
        assert_eq!(line(&lines, "not-connected"), None);
        assert_eq!(home.files(), before);
    }

    #[test]
    fn counting_that_takes_too_long_gives_no_numbers() {
        let home = Home::new();
        let counted = Counted {
            preview: None,
            ..count(&home.path("Seura Photos"), LIMIT)
        };
        assert_eq!(line(&counted.lines(), "edit-files"), None);
        // Nothing waits past the limit.
        let begun = Instant::now();
        count(&home.path("Seura Photos"), Duration::ZERO);
        assert!(begun.elapsed() < LIMIT);
    }

    #[test]
    fn sizes_read_as_the_ui_s_do_acc_6() {
        assert_eq!(size(0, "."), "0 bytes");
        assert_eq!(size(999, "."), "999 bytes");
        assert_eq!(size(2_000, "."), "2 kB");
        assert_eq!(size(1_234_000_000, "."), "1.2 GB");
        assert_eq!(size(1_234_000_000, ","), "1,2 GB");
        assert_eq!(size(345_600_000, "."), "346 MB");
    }

    #[test]
    fn the_report_is_utf_16_with_one_line_for_each() {
        let bytes = ini(&vec![("problem", "José:\r\nno".into())]);
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(
            String::from_utf16(&units).unwrap(),
            "\u{feff}[seura]\r\nproblem=José:  no\r\nfinished=yes\r\n"
        );
    }

    /// Always removed (decision 0013), and nothing else is.
    #[test]
    fn with_nothing_chosen_only_the_web_view_s_data_goes_cln_5() {
        let home = Home::new();
        let removed = home.remove(false, false, false);
        assert!(removed.lines().is_empty());
        assert!(home.trashed().is_empty());
        let thumb = "Seura Photos/Seura Photos Cache/thumbs/ab/one.webp";
        assert_eq!(
            home.files(),
            with(&[&EDIT_FILES[..], &OWN, &[thumb]].concat())
        );
    }

    #[test]
    fn edit_files_alone_leave_seura_s_folder_cln_5() {
        let home = Home::new();
        let cache = "Seura Photos/Seura Photos Cache";
        let removed = home.remove(true, false, false);
        assert_eq!(removed.done.removed, 2);
        assert_eq!(home.trashed(), ["a.jpg.seura.json", "gone.jpg.seura.json"]);
        let mut left = OWN.to_vec();
        let thumb = format!("{cache}/thumbs/ab/one.webp");
        left.push(&thumb);
        assert_eq!(home.files(), with(&left));
    }

    #[test]
    fn the_cache_alone_takes_the_web_view_s_data_too() {
        let home = Home::new();
        let removed = home.remove(false, true, false);
        assert!(removed.problems.is_empty());
        assert!(home.trashed().is_empty());
        assert_eq!(home.files(), with(&[&EDIT_FILES[..], &OWN].concat()));
        assert!(!home.path("Seura Photos/Seura Photos Cache").exists());
    }

    #[test]
    fn seura_s_own_files_take_the_cache_and_leave_edit_files_cln_5() {
        let home = Home::new();
        let removed = home.remove(false, false, true);
        assert!(removed.problems.is_empty());
        assert_eq!(home.trashed(), ["Presets", "marks.json", "settings.json"]);
        assert_eq!(home.files(), with(&EDIT_FILES));
        assert!(!home.path("Seura Photos").exists());
    }

    #[test]
    fn everything_leaves_only_the_user_s_files() {
        let home = Home::new();
        home.write("Seura Photos/notes.txt", b"theirs");
        home.remove(true, true, true);
        assert_eq!(home.files(), with(&["Seura Photos/notes.txt"]));
    }

    /// The settings stay too, since they say where the edit files are, so
    /// the user can keep Seura and try again (CLN-5).
    #[test]
    fn a_recycle_bin_that_refuses_keeps_everything() {
        let home = Home::new();
        let before = home.files();
        let refuse = |_: &[PathBuf]| Err(io::Error::other("no space."));
        let seura = home.path("Seura Photos");
        let removed = remove(&seura, choose(true, true, true), &refuse);
        let lines = removed.lines();
        assert_eq!(
            line(&lines, "problem").unwrap(),
            "2 edit files couldn't be moved to the Recycle Bin (no space)"
        );
        assert_eq!(
            line(&lines, "failed").unwrap(),
            "2 edit files couldn't be moved to the Recycle Bin."
        );
        assert_eq!(home.files(), before);

        // The settings alone: the cache stays with them.
        let removed = remove(&seura, choose(false, true, true), &refuse);
        assert_eq!(removed.problems.len(), 1);
        assert!(home.files().iter().any(|file| file.ends_with("one.webp")));

        // Uninstalling all the same: what can go does.
        let anyway = Chosen {
            anyway: true,
            ..choose(true, true, true)
        };
        let removed = remove(&seura, anyway, &refuse);
        assert_eq!(removed.problems.len(), 2);
        assert_eq!(home.files(), with(&[&EDIT_FILES[..], &OWN].concat()));
    }

    /// A drive that isn't connected keeps its edit files, and they're
    /// counted from the saved index (LIB-6).
    #[test]
    fn edit_files_on_a_drive_that_is_not_connected_are_counted_as_left() {
        let home = Home::new();
        let mut index = Index::with_roots(vec![seura_library::resolve_root(&home.path("Photos"))]);
        let root = index.roots()[0].clone();
        index.scan(&root);
        index
            .save_snapshot(&home.path("Seura Photos/Seura Photos Cache"))
            .unwrap();
        fs::rename(home.path("Photos"), home.path("Unplugged")).unwrap();
        home.settings(&root);

        let lines = count(&home.path("Seura Photos"), LIMIT).lines();
        assert_eq!(line(&lines, "edit-files").unwrap(), "0");
        assert_eq!(line(&lines, "going"), None);
        assert_eq!(
            line(&lines, "not-connected").unwrap(),
            "1 edit file is on a drive that isn't connected, so it'll be left."
        );
        let removed = home.remove(true, false, false);
        assert_eq!((removed.done.removed, removed.done.not_connected), (0, 1));
        // Not a failure.
        assert!(removed.problems.is_empty());
        assert_eq!(removed.lines().len(), 1);
        assert!(home.path("Unplugged/Trip/a.jpg.seura.json").is_file());
    }

    /// The library isn't known then, so edit files are left, and it's said.
    #[test]
    fn unreadable_settings_are_said() {
        let home = Home::new();
        home.write("Seura Photos/settings.json", b"oops");
        let begun = Instant::now();
        let lines = count(&home.path("Seura Photos"), LIMIT).lines();
        assert!(begun.elapsed() < LIMIT, "nothing to wait for");
        assert_eq!(line(&lines, "edit-files"), None);
        assert!(line(&lines, "cache-size").is_some());
        let removed = home.remove(true, false, false);
        assert_eq!(removed.done.removed, 0);
        assert_eq!(removed.problems.len(), 1);
        assert!(home.path("Seura Photos/settings.json").is_file());
        // With nothing chosen, there's nothing to say.
        assert!(home.remove(false, false, false).problems.is_empty());
        assert!(home.path("Photos/Trip/a.jpg.seura.json").is_file());
    }

    #[test]
    fn a_seura_never_used_has_nothing_to_remove() {
        let folder = tempfile::tempdir().unwrap();
        let seura = folder.path().join("Seura Photos");
        let removed = remove(&seura, choose(true, true, true), &|_| {
            panic!("nothing to move")
        });
        assert!(removed.problems.is_empty());
        assert!(!seura.exists());
    }
}
