//! Finds the shader cache Direct3D keeps for Seura on Windows, for the
//! uninstaller (decision 0013, #231). It's `%LOCALAPPDATA%\D3DSCache\<hash>`,
//! a folder for each program that uses the GPU. The hash says nothing, but
//! each `.dxcache` file inside is an SQLite database whose `app_id` table
//! holds the program's full path.
//!
//! Microsoft doesn't document this, so a folder counts as Seura's only when
//! everything in it is as expected and every database names the installed
//! program. Anything else is another program's, or unknown, and is left.
//!
//! The path is read here, by the documented SQLite file format, rather than
//! with an SQLite library, which would be a dependency for one value. Only
//! what a small table needs is understood; anything else reads as unknown.
//! Nothing is written, and a journal beside the file is ignored.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The end of a cache database's name. SQLite's own files beside it add
/// one of [`BESIDE`].
const DATABASE: &str = ".dxcache";
const BESIDE: [&str; 3] = ["-shm", "-wal", "-journal"];

/// The folders in `caches` (`D3DSCache`) that Direct3D keeps for `program`.
pub fn of_program(caches: &Path, program: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(caches) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        // A link isn't a folder here, and is never followed.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|folder| belongs_to(folder, program))
        .collect();
    found.sort();
    found
}

/// Deletes the folders [`of_program`] finds, when Seura is uninstalled
/// (CLN-5; CLAUDE.md rule 5). Windows' own, and made again if needed, so one
/// that can't go is left.
pub fn remove(caches: &Path, program: &Path) {
    for folder in of_program(caches, program) {
        let _ = fs::remove_dir_all(folder);
    }
}

/// Whether everything in `folder` is a shader cache of `program`'s.
fn belongs_to(folder: &Path, program: &Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    let mut databases = 0;
    for entry in entries {
        let Ok(entry) = entry else { return false };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            return false;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(DATABASE) {
            let named = File::open(entry.path())
                .ok()
                .and_then(|file| Database::open(file)?.program());
            if !named.is_some_and(|named| same_path(&named, program)) {
                return false;
            }
            databases += 1;
        } else if !BESIDE
            .iter()
            .any(|end| name.ends_with(&format!("{DATABASE}{end}")))
        {
            return false;
        }
    }
    databases > 0
}

/// Windows' paths differ in case for the same file.
fn same_path(named: &str, program: &Path) -> bool {
    program
        .to_str()
        .is_some_and(|program| named.to_lowercase() == program.to_lowercase())
}

/// A value in a table's row, of the kinds needed here.
#[derive(Debug, PartialEq)]
enum Value {
    Integer(i64),
    Text(String),
    Other,
}

/// An SQLite database, read a page at a time.
struct Database<F> {
    file: F,
    page_size: usize,
    /// The page without the bytes kept for extensions at its end.
    usable: usize,
}

impl<F: Read + Seek> Database<F> {
    fn open(mut file: F) -> Option<Database<F>> {
        let mut header = [0; 100];
        file.seek(SeekFrom::Start(0)).ok()?;
        file.read_exact(&mut header).ok()?;
        // Text as UTF-8, the default.
        if &header[..16] != b"SQLite format 3\0" || header[56..60] != [0, 0, 0, 1] {
            return None;
        }
        let page_size = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 65536,
            size if size >= 512 && size.is_power_of_two() => usize::from(size),
            _ => return None,
        };
        Some(Database {
            file,
            page_size,
            usable: page_size - usize::from(header[20]),
        })
    }

    /// The one program the `app_id` table names.
    fn program(&mut self) -> Option<String> {
        // The first page holds the list of tables: type, name, table, first
        // page, and SQL.
        let mut tables = self.rows(1)?.into_iter().filter(|row| {
            row.first() == Some(&Value::Text("table".into()))
                && row.get(1) == Some(&Value::Text("app_id".into()))
        });
        let (Some(table), None) = (tables.next(), tables.next()) else {
            return None;
        };
        let Some(Value::Integer(page)) = table.get(3) else {
            return None;
        };
        let mut rows = self.rows(u32::try_from(*page).ok()?)?.into_iter();
        // An id, the path, and names and versions.
        let (Some(row), None) = (rows.next(), rows.next()) else {
            return None;
        };
        match row.into_iter().nth(1) {
            Some(Value::Text(path)) => Some(path),
            _ => None,
        }
    }

    /// The rows of a table that fits on one page.
    fn rows(&mut self, number: u32) -> Option<Vec<Vec<Value>>> {
        const TABLE_LEAF: u8 = 0x0d;
        let at = u64::from(number.checked_sub(1)?) * self.page_size as u64;
        let mut page = vec![0; self.page_size];
        self.file.seek(SeekFrom::Start(at)).ok()?;
        self.file.read_exact(&mut page).ok()?;
        // The first page starts with the file's header.
        let head = if number == 1 { 100 } else { 0 };
        if page[head] != TABLE_LEAF {
            return None;
        }
        let count = usize::from(u16::from_be_bytes([page[head + 3], page[head + 4]]));
        (0..count)
            .map(|cell| {
                let pointer = page.get(head + 8 + cell * 2..head + 10 + cell * 2)?;
                let start = usize::from(u16::from_be_bytes([pointer[0], pointer[1]]));
                let mut cell = page.get(start..self.usable)?;
                let length = usize::try_from(varint(&mut cell)?).ok()?;
                let _row_id = varint(&mut cell)?;
                // A longer row goes on in other pages.
                if length > self.usable - 35 {
                    return None;
                }
                row(cell.get(..length)?)
            })
            .collect()
    }
}

/// The values of a row.
fn row(record: &[u8]) -> Option<Vec<Value>> {
    let mut rest = record;
    let header = usize::try_from(varint(&mut rest)?).ok()?;
    let mut kinds = record.get(record.len() - rest.len()..header)?;
    let mut values = record.get(header..)?;
    let mut row = Vec::new();
    while !kinds.is_empty() {
        let kind = varint(&mut kinds)?;
        let length = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return None,
            _ => (kind - 12) / 2,
        };
        let length = usize::try_from(length).ok()?;
        let value = values.get(..length)?;
        values = &values[length..];
        row.push(match kind {
            1..=6 => Value::Integer(
                value
                    .iter()
                    .skip(1)
                    .fold(i64::from(value[0] as i8), |number, byte| {
                        (number << 8) | i64::from(*byte)
                    }),
            ),
            8 | 9 => Value::Integer(kind as i64 - 8),
            13.. if kind % 2 == 1 => Value::Text(String::from_utf8(value.to_vec()).ok()?),
            _ => Value::Other,
        });
    }
    Some(row)
}

/// SQLite's variable-length number, taken from the front of `bytes`.
fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for at in 0..9 {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        if at == 8 {
            return Some((number << 8) | u64::from(*byte));
        }
        number = (number << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some(number);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEURA: &str = r"C:\Users\José\AppData\Local\Seura Photos\seura-photos.exe";

    /// A row as SQLite writes it: texts, or numbers of one byte.
    fn cell(id: u8, values: &[Value]) -> Vec<u8> {
        let (mut kinds, mut data) = (Vec::new(), Vec::new());
        for value in values {
            match value {
                Value::Integer(number) => {
                    kinds.push(1);
                    data.push(*number as u8);
                }
                Value::Text(text) => {
                    let kind = text.len() * 2 + 13;
                    if kind > 0x7f {
                        kinds.push((kind >> 7) as u8 | 0x80);
                    }
                    kinds.push((kind & 0x7f) as u8);
                    data.extend(text.as_bytes());
                }
                Value::Other => kinds.push(0),
            }
        }
        let mut record = vec![kinds.len() as u8 + 1];
        record.extend(kinds);
        record.extend(data);
        let mut cell = Vec::new();
        if record.len() > 0x7f {
            cell.push((record.len() >> 7) as u8 | 0x80);
        }
        cell.push((record.len() & 0x7f) as u8);
        cell.push(id);
        cell.extend(record);
        cell
    }

    fn page(head: usize, cells: &[Vec<u8>]) -> Vec<u8> {
        let mut page = vec![0; 4096];
        page[head] = 0x0d;
        page[head + 4] = cells.len() as u8;
        let mut end = page.len();
        for (at, cell) in cells.iter().enumerate() {
            end -= cell.len();
            page[end..end + cell.len()].copy_from_slice(cell);
            let pointer = head + 8 + at * 2;
            page[pointer..pointer + 2].copy_from_slice(&(end as u16).to_be_bytes());
        }
        page
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn table(name: &str, page: i64) -> [Value; 5] {
        let sql = format!("CREATE TABLE {name}(id INTEGER PRIMARY KEY, exe_path TEXT)");
        [
            text("table"),
            text(name),
            text(name),
            Value::Integer(page),
            text(&sql),
        ]
    }

    /// A database like Direct3D's, naming these programs.
    fn database(programs: &[&str]) -> Vec<u8> {
        let mut file = page(
            100,
            &[cell(1, &table("keys", 3)), cell(2, &table("app_id", 2))],
        );
        file[..16].copy_from_slice(b"SQLite format 3\0");
        file[16..18].copy_from_slice(&4096u16.to_be_bytes());
        file[59] = 1;
        let rows: Vec<_> = programs
            .iter()
            .enumerate()
            .map(|(id, program)| {
                cell(
                    id as u8,
                    &[Value::Other, text(program), Value::Other, Value::Integer(0)],
                )
            })
            .collect();
        file.extend(page(0, &rows));
        file.extend(page(0, &[]));
        file
    }

    fn named(file: Vec<u8>) -> Option<String> {
        Database::open(std::io::Cursor::new(file))?.program()
    }

    #[test]
    fn the_program_is_read_from_the_database() {
        assert_eq!(named(database(&[SEURA])).as_deref(), Some(SEURA));
        // One that can't be told, or isn't a database at all.
        assert_eq!(named(database(&[])), None);
        assert_eq!(named(database(&[SEURA, r"C:\Games\game.exe"])), None);
        assert_eq!(named(b"not a database".to_vec()), None);
    }

    #[test]
    fn a_damaged_database_is_unknown_and_never_a_panic() {
        let whole = database(&[SEURA]);
        for length in (0..whole.len()).step_by(97) {
            let _ = named(whole[..length].to_vec());
        }
        // Every byte that matters, changed one at a time.
        for at in (0..200).chain(3700..4200).chain(8000..8192) {
            for value in [0x00, 0x7f, 0xff] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                let _ = named(damaged);
            }
        }
    }

    #[test]
    fn only_folders_wholly_seura_s_are_found() {
        let caches = tempfile::tempdir().unwrap();
        let make = |folder: &str, files: &[(&str, Vec<u8>)]| {
            let folder = caches.path().join(folder);
            fs::create_dir(&folder).unwrap();
            for (name, bytes) in files {
                fs::write(folder.join(name), bytes).unwrap();
            }
            folder
        };
        let ours = || database(&[SEURA]);
        let other = || database(&[r"C:\Games\game.exe"]);
        let seura = make(
            "1a",
            &[
                ("gpu.dxcache", ours()),
                ("gpu.dxcache-shm", vec![]),
                ("gpu.dxcache-wal", vec![]),
                ("d3d.dxcache", database(&[&SEURA.to_uppercase()])),
            ],
        );
        make("2b", &[("gpu.dxcache", other())]);
        make("3c", &[("a.dxcache", ours()), ("b.dxcache", other())]);
        make("4d", &[("gpu.dxcache", ours()), ("notes.txt", vec![])]);
        make("5e", &[("gpu.dxcache", b"unknown".to_vec())]);
        make("6f", &[("gpu.dxcache-wal", vec![])]);
        make("7a", &[]);
        let nested = make("8b", &[("gpu.dxcache", ours())]);
        fs::create_dir(nested.join("folder")).unwrap();
        // Another build of Seura, elsewhere.
        make(
            "9c",
            &[("gpu.dxcache", database(&[r"D:\seura\seura-photos.exe"]))],
        );
        fs::write(caches.path().join("file.dxcache"), ours()).unwrap();

        let found = of_program(caches.path(), Path::new(SEURA));
        assert_eq!(found, std::slice::from_ref(&seura));
        let there = || fs::read_dir(caches.path()).unwrap().count();
        let before = there();
        remove(caches.path(), Path::new(SEURA));
        assert!(!seura.exists());
        assert_eq!(there(), before - 1);
        assert!(of_program(&caches.path().join("none"), Path::new(SEURA)).is_empty());
    }
}
