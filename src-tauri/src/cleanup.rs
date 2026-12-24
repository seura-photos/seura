//! The Clean up dialog's work (CLN-1 to CLN-4): edit files, through
//! `seura_library`'s Clean up; the cache, as Settings clears it; and a full
//! reset, which removes all of Seura's own files and starts again with the
//! Welcome screen.
//!
//! Seura's own files go to the Recycle Bin or Trash, by name, so anything
//! else the user put in the `Seura Photos` folder stays. The cache is
//! deleted directly (decision 0018), and so is the `Seura Photos` folder
//! itself, only if it's empty at that moment (CLAUDE.md rule 5).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use seura_library::{CleanupProblem, CleanupReport, CleanupScope, FolderId, Index};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

use crate::library::{AppSettings, Library, LibraryChanged};
use crate::presets::{PRESETS_FOLDER, Presets};
use crate::synced::{Removal, Trashed};
use crate::{cache, locations};

/// Which files Clean up looks at (CLN-1). A folder is named by its id, or as
/// a library folder by its position when it has no photos of its own: the UI
/// never sends a path (decision 0009).
#[derive(Clone, Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CleanupWhere {
    Folder {
        id: Option<u32>,
        root: Option<u32>,
        subfolders: bool,
    },
    Library,
    Orphans,
}

/// What to remove (CLN-2). `everything` is a full reset, which includes the
/// cache; edit files are always their own choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupChoices {
    pub edit_files: bool,
    pub cache: bool,
    pub everything: bool,
}

/// What would go, before anything does (CLN-3).
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupSummary {
    /// Every edit file that would go.
    pub edit_files: u32,
    /// Of those, the ones whose photo is gone.
    pub orphans: u32,
    /// Edit files that would be left, on drives that aren't connected.
    pub not_connected: u32,
    /// In bytes.
    pub size: f64,
    /// Photos that would lose edits, tags or a rating.
    pub photos_losing: u32,
    /// Of those, the ones with edits, to export first.
    pub edited: Vec<u32>,
}

/// What Clean up did, in numbers of edit files, and what it couldn't do.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupDone {
    pub removed: u32,
    /// Left where they are: in a read-only folder (TAG-7).
    pub read_only: u32,
    /// Left where they are: on a drive with no Recycle Bin or Trash.
    pub no_trash: u32,
    /// Left where they are: macOS refuses Seura the Trash there (#112).
    pub file_provider: u32,
    /// Left where they are: their drive isn't connected (LIB-6).
    pub not_connected: u32,
    /// Left for another reason.
    pub failed: u32,
    /// The first such reason, in the system's words, if it gave one.
    pub failed_reason: Option<String>,
    /// Why the cache wasn't cleared completely, if it wasn't.
    pub cache_problem: Option<String>,
    /// Seura was reset: the UI starts again, with the Welcome screen.
    pub reset: bool,
    /// Why Seura wasn't reset, if it was asked for and couldn't be.
    pub reset_problem: Option<String>,
}

impl CleanupDone {
    pub fn of(report: &CleanupReport) -> CleanupDone {
        let mut done = CleanupDone {
            removed: report.removed as u32,
            ..CleanupDone::default()
        };
        for (_, problem) in &report.left {
            match problem {
                CleanupProblem::ReadOnly => done.read_only += 1,
                CleanupProblem::NoTrash => done.no_trash += 1,
                CleanupProblem::FileProvider => done.file_provider += 1,
                CleanupProblem::NotConnected => done.not_connected += 1,
                CleanupProblem::Failed(reason) => {
                    done.failed += 1;
                    if !reason.is_empty() {
                        done.failed_reason.get_or_insert_with(|| reason.clone());
                    }
                }
            }
        }
        done
    }
}

/// The core's scope for the UI's.
fn scope(index: &Index, place: &CleanupWhere) -> Result<CleanupScope, String> {
    Ok(match place {
        CleanupWhere::Library => CleanupScope::Library,
        CleanupWhere::Orphans => CleanupScope::Orphans,
        CleanupWhere::Folder {
            id,
            root,
            subfolders,
        } => {
            let folder = match (id, root) {
                (Some(id), _) => index
                    .folder(FolderId::new(*id))
                    .map(|folder| folder.path.clone()),
                (None, Some(root)) => index.roots().get(*root as usize).cloned(),
                (None, None) => None,
            };
            CleanupScope::Folder {
                folder: folder.ok_or("that folder isn't in the library")?,
                subfolders: *subfolders,
            }
        }
    })
}

/// Whether these choices can be made for that scope: the cache and a full
/// reset belong to the whole library (CLN-1).
fn allowed(place: &CleanupWhere, choices: CleanupChoices) -> bool {
    matches!(place, CleanupWhere::Library) || !(choices.cache || choices.everything)
}

/// What the edit files' choice would remove (CLN-3).
pub fn preview<R: Runtime>(
    app: &AppHandle<R>,
    place: &CleanupWhere,
) -> Result<CleanupSummary, String> {
    let library = app.state::<Library>();
    let scope = scope(&library.index.read().expect("index lock"), place)?;
    let preview = Index::cleanup_preview(&library.index, &scope);
    Ok(CleanupSummary {
        edit_files: preview.edit_files as u32,
        orphans: preview.orphans as u32,
        not_connected: preview.not_connected as u32,
        size: preview.size as f64,
        photos_losing: preview.photos_losing as u32,
        edited: preview.edited.iter().map(|id| id.value()).collect(),
    })
}

/// Removes what was chosen, once the user has confirmed (CLN-2, CLN-4).
pub fn run<R: Runtime>(
    app: &AppHandle<R>,
    place: &CleanupWhere,
    choices: CleanupChoices,
) -> Result<CleanupDone, String> {
    if !allowed(place, choices) {
        return Err("only edit files can be removed there".into());
    }
    let library = app.state::<Library>();
    let mut done = CleanupDone::default();
    if choices.edit_files {
        let scope = scope(&library.index.read().expect("index lock"), place)?;
        let trashed = Trashed::default();
        done = CleanupDone::of(&library.clean_up(app, &scope, &|paths| trashed.trash_all(paths)));
        // A cloud service may report these as deleted (FIL-1). After a
        // reset there's nowhere to remember that it was said.
        if !choices.everything {
            trashed.explain(app, Removal::CleanUp);
        }
    }
    if choices.everything {
        match reset(app) {
            Ok(cache_problem) => {
                done.reset = true;
                done.cache_problem = cache_problem;
            }
            Err(problem) => done.reset_problem = Some(problem),
        }
    } else if choices.cache {
        done.cache_problem = cache::clear(app).err();
    }
    Ok(done)
}

/// Seura's own files, apart from the cache (CLN-2).
const OWN_FILES: [&str; 4] = [
    seura_library::SETTINGS_FILE,
    PRESETS_FOLDER,
    seura_library::MARKS_FILE,
    seura_library::UNREADABLE_FOLDER,
];

/// Moves Seura's own files in its folder to the Recycle Bin or Trash, by
/// name, with `trash_all`. What's still there afterwards didn't go, whatever
/// the system said.
pub fn trash_own_files(
    seura: &Path,
    trash_all: &dyn Fn(&[PathBuf]) -> io::Result<()>,
) -> Result<(), String> {
    let there = || -> Vec<PathBuf> {
        OWN_FILES
            .iter()
            .map(|name| seura.join(name))
            .filter(|path| fs::symlink_metadata(path).is_ok())
            .collect()
    };
    let own = there();
    if own.is_empty() {
        return Ok(());
    }
    let result = trash_all(&own);
    match there().first() {
        None => Ok(()),
        Some(left) => Err(match result {
            Err(error) => error.to_string(),
            Ok(()) => format!("{} is still there", left.display()),
        }),
    }
}

/// Removes Seura's folder after a full reset, only if it's empty at that
/// moment (CLAUDE.md rule 5): `remove_dir` fails on one with anything in it.
pub fn remove_empty_folder(seura: &Path) {
    let _ = fs::remove_dir(seura);
}

/// A full reset (CLN-2): Seura's own files go, the library is forgotten, and
/// the Welcome screen comes back, which writes nothing until Get started
/// (SET-1). Photos and edit files aren't touched. If the files can't go to
/// the Trash, nothing is forgotten. Returns why the cache wasn't cleared
/// completely, if it wasn't.
fn reset<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
    let _changing = cache::changing();
    let seura = locations::seura_folder(app).map_err(|error| error.to_string())?;
    // The Mac's Settings window shows, and could save, what's going.
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window(crate::settings_page::WINDOW) {
        let _ = window.destroy();
    }
    let library = app.state::<Library>();
    let presets = app.state::<Presets>();
    let old = library.cache();
    // Not while the folder it watches goes.
    presets.stop_watching();
    let forgotten = library.forget(app, &seura, || {
        trash_own_files(&seura, &seura_library::move_all_to_trash)
    });
    if let Err(problem) = forgotten {
        presets.watch(app);
        return Err(problem);
    }
    let cleared = cache::remove_for_reset(&seura, &old);
    app.state::<AppSettings>()
        .start_again(&seura, cleared.leftovers);
    remove_empty_folder(&seura);
    app.state::<crate::welcome::Welcome>().start_again();
    crate::presets::changed(app);
    let _ = LibraryChanged.emit(app);
    Ok(cleared.problem)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Seura's folder with everything of its own in it but the cache.
    fn seura_folder() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let seura = home.path().join("Seura Photos");
        fs::create_dir_all(seura.join("Presets")).unwrap();
        fs::write(seura.join("Presets/Warm.json"), b"preset").unwrap();
        fs::create_dir_all(seura.join("Unreadable edit files")).unwrap();
        fs::write(seura.join("settings.json"), b"{}").unwrap();
        fs::write(seura.join("marks.json"), b"[]").unwrap();
        (home, seura)
    }

    /// A stand-in for the Trash, noting what it was given.
    fn trash_to(trash: &Path, sent: &RefCell<Vec<String>>, paths: &[PathBuf]) -> io::Result<()> {
        for path in paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(path, trash.join(&name))?;
            sent.borrow_mut().push(name);
        }
        Ok(())
    }

    #[test]
    fn a_full_reset_trashes_seura_s_own_files_and_its_empty_folder_cln_2() {
        let (_home, seura) = seura_folder();
        let trash = tempfile::tempdir().unwrap();
        let sent = RefCell::new(Vec::new());
        trash_own_files(&seura, &|paths| trash_to(trash.path(), &sent, paths)).unwrap();
        let mut sent = sent.into_inner();
        sent.sort();
        assert_eq!(
            sent,
            [
                "Presets",
                "Unreadable edit files",
                "marks.json",
                "settings.json"
            ]
        );
        // Whole, so Put Back restores them.
        assert_eq!(
            fs::read(trash.path().join("Presets/Warm.json")).unwrap(),
            b"preset"
        );
        remove_empty_folder(&seura);
        assert!(!seura.exists());
    }

    #[test]
    fn a_full_reset_leaves_the_user_s_files_and_the_folder_holding_them() {
        let (_home, seura) = seura_folder();
        fs::write(seura.join("notes.txt"), b"theirs").unwrap();
        let trash = tempfile::tempdir().unwrap();
        let sent = RefCell::new(Vec::new());
        trash_own_files(&seura, &|paths| trash_to(trash.path(), &sent, paths)).unwrap();
        assert!(!sent.borrow().contains(&"notes.txt".to_string()));
        remove_empty_folder(&seura);
        assert_eq!(fs::read(seura.join("notes.txt")).unwrap(), b"theirs");
    }

    #[test]
    fn a_trash_that_refuses_stops_the_reset() {
        let (_home, seura) = seura_folder();
        let refused = trash_own_files(&seura, &|_| Err(io::Error::other("no Trash here")));
        assert_eq!(refused, Err("no Trash here".into()));
        // Said to have worked, but the files are still there.
        assert!(trash_own_files(&seura, &|_| Ok(())).is_err());
        assert!(seura.join("settings.json").is_file());
    }

    #[test]
    fn nothing_of_seura_s_is_nothing_to_do() {
        let home = tempfile::tempdir().unwrap();
        trash_own_files(home.path(), &|_| panic!("nothing to move")).unwrap();
    }

    #[test]
    fn the_cache_and_a_reset_are_for_the_whole_library_only_cln_1() {
        let folder = CleanupWhere::Folder {
            id: Some(0),
            root: None,
            subfolders: true,
        };
        let choices = |cache, everything| CleanupChoices {
            edit_files: true,
            cache,
            everything,
        };
        for place in [&folder, &CleanupWhere::Orphans] {
            assert!(allowed(place, choices(false, false)));
            assert!(!allowed(place, choices(true, false)));
            assert!(!allowed(place, choices(false, true)));
        }
        assert!(allowed(&CleanupWhere::Library, choices(true, true)));
    }

    #[test]
    fn a_folder_that_isn_t_in_the_library_is_refused() {
        let place = CleanupWhere::Folder {
            id: None,
            root: Some(3),
            subfolders: false,
        };
        assert!(scope(&Index::new(), &place).is_err());
    }
}
