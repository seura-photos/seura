//! Clean up (M7 slice 4; CLN-1 to CLN-4): for each scope, photos are never
//! touched (rule 1), nothing is written (rule 2), and the only files removed
//! are the scope's edit files, every one through the Recycle Bin or Trash
//! (rule 5), arriving there byte for byte. A file of the user's, even one
//! named nearly like an edit file, stays.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use seura_edit::{Edit, EditDocument, EditFile, edit_file_path};
use seura_library::{CleanupScope, Index};

use crate::library::{Library, Snapshot};
use crate::{WRITER, act, now};

/// Every photo rated, an orphaned edit file in `Summer` and another in a
/// folder with no photos left, and the user's own files beside them.
fn library() -> Library {
    let library = Library::new();
    for photo in library.photos() {
        let mut file = EditFile::create(
            &edit_file_path(&photo),
            EditDocument::new_for_photo(&library.identity(&photo)),
        );
        file.document
            .apply(&act("Rating", vec![Edit::Rating(4)]), now())
            .unwrap();
        file.save(WRITER, now()).unwrap();
    }
    let summer = library.root().join("Summer");
    fs::write(
        summer.join("deleted.jpg.seura.json"),
        b"{\"an\": \"orphan\"}",
    )
    .unwrap();
    let moved = library.root().join("Moved away");
    fs::create_dir(&moved).unwrap();
    fs::write(moved.join("old.jpg.seura.json"), b"{\"an\": \"orphan\"}").unwrap();
    fs::write(moved.join("list.txt"), b"the user's").unwrap();
    fs::write(summer.join("notes.txt"), b"the user's").unwrap();
    fs::write(summer.join("notes.seura.json.bak"), b"also the user's").unwrap();
    library
}

fn scanned(library: &Library) -> RwLock<Index> {
    let mut index = Index::new();
    index.add_root(library.root()).unwrap();
    let root = index.roots()[0].clone();
    index.scan(&root);
    RwLock::new(index)
}

/// Runs Clean up with a stand-in for the Trash, and checks every rule. The
/// files expected to go are given relative to the library.
fn check(library: &Library, scope: &CleanupScope, expected: &[&str]) {
    let index = scanned(library);
    let trash = tempfile::tempdir().unwrap();
    let mut expected: Vec<String> = expected.iter().map(|path| path.to_string()).collect();
    expected.sort();
    let bytes: Vec<Vec<u8>> = expected
        .iter()
        .map(|path| fs::read(library.root().join(path)).unwrap())
        .collect();
    let before = Snapshot::of(library.root());
    let sent: RefCell<Vec<PathBuf>> = RefCell::new(Vec::new());

    let report = Index::clean_up(&index, scope, &|paths| {
        for path in paths {
            let n = sent.borrow().len();
            fs::rename(path, trash.path().join(n.to_string()))?;
            sent.borrow_mut().push(path.clone());
        }
        Ok(())
    });

    assert_eq!(report.removed, expected.len(), "{scope:?}: {report:?}");
    assert!(report.left.is_empty(), "{scope:?}: {report:?}");
    let after = Snapshot::of(library.root());
    // Only the expected edit files left the library, and nothing else changed.
    assert_eq!(after.removed_since(&before), expected, "{scope:?}");
    assert!(after.added_since(&before).is_empty(), "{scope:?}");
    assert!(after.changed_since(&before).is_empty(), "{scope:?}");
    // Rule 1, explicitly: every photo is exactly as it was.
    for photo in library.photos() {
        let relative = library.relative(&photo);
        assert_eq!(before.get(&relative), after.get(&relative), "{relative}");
    }
    // Everything removed went through the Trash, byte for byte.
    let sent = sent.into_inner();
    let mut arrived: Vec<(String, Vec<u8>)> = sent
        .iter()
        .enumerate()
        .map(|(n, path)| {
            (
                relative_name(library, path),
                fs::read(trash.path().join(n.to_string())).unwrap(),
            )
        })
        .collect();
    arrived.sort();
    let wanted: Vec<(String, Vec<u8>)> = expected.into_iter().zip(bytes).collect();
    assert_eq!(arrived, wanted, "{scope:?}");
}

/// A path the index spelled its own way, relative to the library.
fn relative_name(library: &Library, path: &Path) -> String {
    let root = fs::canonicalize(library.root()).unwrap();
    let folder = fs::canonicalize(path.parent().unwrap()).unwrap();
    let mut relative = folder
        .strip_prefix(&root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    if !relative.is_empty() {
        relative.push('/');
    }
    relative.push_str(&path.file_name().unwrap().to_string_lossy());
    relative
}

#[test]
fn cln_1_a_folder_without_subfolders() {
    let library = library();
    check(
        &library,
        &CleanupScope::Folder {
            folder: library.root().join("Summer"),
            subfolders: false,
        },
        &[
            "Summer/IMG_0001.heic.seura.json",
            "Summer/IMG_0001.jpg.seura.json",
            "Summer/beach.png.seura.json",
            "Summer/deleted.jpg.seura.json",
        ],
    );
}

#[test]
fn cln_1_a_folder_with_subfolders() {
    let library = library();
    check(
        &library,
        &CleanupScope::Folder {
            folder: library.root().join("Summer"),
            subfolders: true,
        },
        &[
            "Summer/Day 2/IMG_0002.JPG.seura.json",
            "Summer/IMG_0001.heic.seura.json",
            "Summer/IMG_0001.jpg.seura.json",
            "Summer/beach.png.seura.json",
            "Summer/deleted.jpg.seura.json",
        ],
    );
}

#[test]
fn cln_1_the_whole_library() {
    let library = library();
    check(
        &library,
        &CleanupScope::Library,
        &[
            "Moved away/old.jpg.seura.json",
            "Summer/Day 2/IMG_0002.JPG.seura.json",
            "Summer/IMG_0001.heic.seura.json",
            "Summer/IMG_0001.jpg.seura.json",
            "Summer/beach.png.seura.json",
            "Summer/deleted.jpg.seura.json",
            "Winter/snow.jpeg.seura.json",
        ],
    );
}

#[test]
fn cln_1_only_orphaned_edit_files() {
    let library = library();
    check(
        &library,
        &CleanupScope::Orphans,
        &[
            "Moved away/old.jpg.seura.json",
            "Summer/deleted.jpg.seura.json",
        ],
    );
}

#[test]
fn cln_4_what_was_removed_comes_back_when_put_back() {
    let library = library();
    let index = scanned(&library);
    let photo = library.photos()[0].clone();
    let edit_file = edit_file_path(&photo);
    let kept = fs::read(&edit_file).unwrap();
    let trash = tempfile::tempdir().unwrap();
    let scope = CleanupScope::Folder {
        folder: library.root().join("Summer"),
        subfolders: false,
    };

    Index::clean_up(&index, &scope, &|paths| {
        for path in paths {
            fs::rename(path, trash.path().join(path.file_name().unwrap()))?;
        }
        Ok(())
    });
    assert!(!edit_file.exists());

    // Put back from the Trash, the next scan reads the rating again.
    fs::rename(
        trash.path().join(edit_file.file_name().unwrap()),
        &edit_file,
    )
    .unwrap();
    assert_eq!(fs::read(&edit_file).unwrap(), kept);
    let mut index = index.into_inner().unwrap();
    let root = index.roots()[0].clone();
    index.scan(&root);
    let id = index
        .photo_ids()
        .find(|id| {
            index.path(*id).is_some_and(|path| {
                fs::canonicalize(path).unwrap() == fs::canonicalize(&photo).unwrap()
            })
        })
        .unwrap();
    assert_eq!(index.photo(id).unwrap().rating, 4);
}
