//! Clean up for the Windows uninstaller (CLN-5): the installed app, run
//! without a window before it's removed. It counts what would go, or
//! removes what was chosen, as Clean up does for the whole library, and
//! prints the outcome for the uninstaller to read.
//!
//! `seura-photos --uninstalling count`
//! `seura-photos --uninstalling remove [edit-files] [cache] [own-files]`
//!
//! The app must not be running: the uninstaller closes it first. Unlike the
//! app, this saves nothing: not the settings, nor the index it reads. The
//! rest is the same code, so the same rules hold: photos are never touched,
//! edit files and Seura's own files go to the Recycle Bin, and what can't
//! go there is left (CLN-4).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use seura_library::{CleanupPreview, CleanupScope, Index, Settings, SettingsFile};
use tauri::Manager;

use crate::cleanup::{CleanupChoices, CleanupDone};
use crate::{cache, cleanup, library, locations, shader_cache};

/// The first argument, which nothing else starts the app with.
const SWITCH: &str = "--uninstalling";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Count,
    Remove(CleanupChoices),
}

/// What the arguments ask for: `None` when they aren't for the uninstaller,
/// and an error for anything not understood, so nothing is removed on a
/// guess.
fn request(args: &[OsString]) -> Option<Result<Request, String>> {
    let (first, rest) = args.split_first()?;
    if first != SWITCH {
        return None;
    }
    let words: Vec<_> = rest.iter().map(|word| word.to_string_lossy()).collect();
    let words: Vec<&str> = words.iter().map(|word| &**word).collect();
    Some(match words.split_first() {
        Some((&"count", [])) => Ok(Request::Count),
        Some((&"remove", chosen)) if !chosen.is_empty() => {
            let mut choices = CleanupChoices::default();
            for word in chosen {
                match *word {
                    "edit-files" => choices.edit_files = true,
                    "cache" => choices.cache = true,
                    "own-files" => choices.everything = true,
                    other => return Some(Err(format!("unknown choice: {other}"))),
                }
            }
            Ok(Request::Remove(choices))
        }
        _ => Err("expected count, or remove and what to remove".into()),
    })
}

/// Does what the arguments ask for, if they're the uninstaller's, and
/// returns the program's exit code: 0 when it ran, whatever was left, and 2
/// when it couldn't. `None` starts the app as usual.
pub fn run(args: &[OsString]) -> Option<i32> {
    let result = request(args)?.and_then(|request| {
        // Only for the folders Tauri knows; no window is made, and the
        // app's setup doesn't run.
        let app = tauri::Builder::default()
            .build(crate::context())
            .map_err(|error| error.to_string())?;
        let seura = locations::seura_folder(app.handle()).map_err(|error| error.to_string())?;
        let caches = app
            .path()
            .local_data_dir()
            .map_err(|error| error.to_string())?
            .join("D3DSCache");
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut lines = match request {
            Request::Count => count(&seura).lines(),
            Request::Remove(choices) => {
                remove(&seura, choices, &seura_library::move_all_to_trash).lines()
            }
        };
        // Only found so far: whether it's removed waits for the design (#231).
        for folder in shader_cache::of_program(&caches, &program) {
            lines.push(("shader-cache", folder.display().to_string()));
        }
        Ok(lines)
    });
    let (code, lines) = match result {
        Ok(lines) => (0, lines),
        Err(problem) => (2, vec![("problem", problem)]),
    };
    let mut out = io::stdout().lock();
    for (name, value) in lines {
        // One line each, whatever the system's message holds.
        let value = value.replace(['\r', '\n'], " ");
        // Nobody may be reading.
        let _ = writeln!(out, "{name}={value}");
    }
    let _ = out.flush();
    Some(code)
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

/// What `count` says.
struct Counted {
    preview: CleanupPreview,
    problem: Option<String>,
}

fn count(seura: &Path) -> Counted {
    let found = Found::read(seura);
    Counted {
        preview: Index::cleanup_preview(&found.index(), &CleanupScope::Library),
        problem: found.problem,
    }
}

/// What `remove` did.
struct Removed {
    done: CleanupDone,
    problem: Option<String>,
}

/// Removes what was chosen. The edit files go first, since the settings say
/// where they are.
fn remove(
    seura: &Path,
    choices: CleanupChoices,
    trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>,
) -> Removed {
    let found = Found::read(seura);
    let mut done = CleanupDone::default();
    if choices.edit_files {
        let report = Index::clean_up(&found.index(), &CleanupScope::Library, trash_all);
        done = CleanupDone::of(&report);
    }
    if choices.everything {
        // As in a reset: if these can't go, the cache stays with them.
        match cleanup::trash_own_files(seura, trash_all) {
            Ok(()) => done.reset = true,
            Err(problem) => done.reset_problem = Some(problem),
        }
    }
    if done.reset || (choices.cache && !choices.everything) {
        done.cache_problem =
            cache::remove_when_closed(seura, &found.cache, &found.settings.leftover_caches).err();
    }
    if done.reset {
        cleanup::remove_empty_folder(seura);
    }
    Removed {
        done,
        problem: found.problem,
    }
}

type Lines = Vec<(&'static str, String)>;

/// Adds a line for each problem there is.
fn problems<const N: usize>(lines: &mut Lines, found: [(&'static str, Option<String>); N]) {
    lines.extend(
        found
            .into_iter()
            .filter_map(|(name, problem)| Some((name, problem?))),
    );
}

impl Counted {
    fn lines(self) -> Lines {
        let mut lines = vec![
            ("edit-files", self.preview.edit_files.to_string()),
            ("orphans", self.preview.orphans.to_string()),
            ("photos-losing", self.preview.photos_losing.to_string()),
            ("edited-photos", self.preview.edited.len().to_string()),
            ("not-connected", self.preview.not_connected.to_string()),
        ];
        problems(&mut lines, [("settings-problem", self.problem)]);
        lines
    }
}

impl Removed {
    fn lines(self) -> Lines {
        let done = self.done;
        let mut lines = vec![
            ("removed", done.removed.to_string()),
            ("read-only", done.read_only.to_string()),
            ("no-trash", done.no_trash.to_string()),
            ("not-connected", done.not_connected.to_string()),
            ("failed", done.failed.to_string()),
        ];
        problems(
            &mut lines,
            [
                ("failed-reason", done.failed_reason),
                ("cache-problem", done.cache_problem),
                ("own-files-problem", done.reset_problem),
                ("settings-problem", self.problem),
            ],
        );
        lines
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use super::*;

    /// Enough to be taken for a photo: the scan looks at the first bytes.
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0 a photo";
    const EDITED: &str = r#"{"format":"seura-edit","version":"1.0","rating":4}"#;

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
            let choices = CleanupChoices {
                edit_files,
                cache,
                everything,
            };
            remove(&self.path("Seura Photos"), choices, &|paths| {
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
        let ask = |words: &[&str]| {
            let args: Vec<OsString> = words.iter().map(OsString::from).collect();
            request(&args)
        };
        // The app starts as usual.
        assert_eq!(ask(&[]), None);
        assert_eq!(ask(&["photo.jpg"]), None);
        assert_eq!(ask(&["count"]), None);

        assert_eq!(ask(&[SWITCH, "count"]), Some(Ok(Request::Count)));
        let choices = CleanupChoices {
            edit_files: true,
            cache: true,
            everything: false,
        };
        assert_eq!(
            ask(&[SWITCH, "remove", "cache", "edit-files"]),
            Some(Ok(Request::Remove(choices)))
        );
        for wrong in [
            &[SWITCH][..],
            &[SWITCH, "remove"],
            &[SWITCH, "count", "cache"],
            &[SWITCH, "remove", "cache", "everything"],
            &[SWITCH, "cache"],
        ] {
            assert!(matches!(ask(wrong), Some(Err(_))), "{wrong:?}");
        }
    }

    #[test]
    fn counting_changes_nothing_cln_3() {
        let home = Home::new();
        let before = home.files();
        let counted = count(&home.path("Seura Photos"));
        assert_eq!(counted.preview.edit_files, 2);
        assert_eq!(counted.preview.orphans, 1);
        assert_eq!(counted.preview.photos_losing, 1);
        assert_eq!(home.files(), before);
    }

    #[test]
    fn edit_files_alone_leave_seura_s_folder_cln_5() {
        let home = Home::new();
        let cache = "Seura Photos/Seura Photos Cache";
        let removed = home.remove(true, false, false);
        assert_eq!(removed.done.removed, 2);
        assert_eq!(home.trashed(), ["a.jpg.seura.json", "gone.jpg.seura.json"]);
        let mut left = OWN.to_vec();
        let (thumb, web) = (
            format!("{cache}/thumbs/ab/one.webp"),
            format!("{cache}/WebView/EBWebView/Local State"),
        );
        left.extend([&*thumb, &*web]);
        assert_eq!(home.files(), with(&left));
    }

    #[test]
    fn the_cache_alone_takes_the_web_view_s_data_too() {
        let home = Home::new();
        let removed = home.remove(false, true, false);
        assert_eq!(removed.done.cache_problem, None);
        assert!(home.trashed().is_empty());
        assert_eq!(home.files(), with(&[&EDIT_FILES[..], &OWN].concat()));
        assert!(!home.path("Seura Photos/Seura Photos Cache").exists());
    }

    #[test]
    fn seura_s_own_files_take_the_cache_and_leave_edit_files_cln_5() {
        let home = Home::new();
        let removed = home.remove(false, false, true);
        assert!(removed.done.reset);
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

    #[test]
    fn a_recycle_bin_that_refuses_keeps_everything() {
        let home = Home::new();
        let before = home.files();
        let choices = CleanupChoices {
            edit_files: true,
            cache: true,
            everything: true,
        };
        let removed = remove(&home.path("Seura Photos"), choices, &|_| {
            Err(io::Error::other("no Recycle Bin"))
        });
        assert_eq!((removed.done.removed, removed.done.failed), (0, 2));
        assert_eq!(
            removed.done.reset_problem.as_deref(),
            Some("no Recycle Bin")
        );
        assert_eq!(home.files(), before);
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

        assert_eq!(count(&home.path("Seura Photos")).preview.not_connected, 1);
        let removed = home.remove(true, false, false);
        assert_eq!((removed.done.removed, removed.done.not_connected), (0, 1));
        assert!(home.path("Unplugged/Trip/a.jpg.seura.json").is_file());
    }

    /// The library isn't known then, so edit files are left, and it's said.
    #[test]
    fn unreadable_settings_are_said() {
        let home = Home::new();
        home.write("Seura Photos/settings.json", b"oops");
        assert!(count(&home.path("Seura Photos")).problem.is_some());
        let removed = home.remove(true, false, false);
        assert_eq!(removed.done.removed, 0);
        assert!(removed.problem.is_some());
        assert!(home.path("Photos/Trip/a.jpg.seura.json").is_file());
    }

    #[test]
    fn a_seura_never_used_has_nothing_to_remove() {
        let folder = tempfile::tempdir().unwrap();
        let seura = folder.path().join("Seura Photos");
        let choices = CleanupChoices {
            edit_files: true,
            cache: true,
            everything: true,
        };
        let removed = remove(&seura, choices, &|_| panic!("nothing to move"));
        assert_eq!(removed.done.cache_problem, None);
        assert!(!seura.exists());
    }
}
