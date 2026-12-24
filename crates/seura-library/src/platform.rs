//! What the scanner skips or treats carefully, per platform (decision 0006):
//! hidden and system items (LIB-7), and cloud placeholders, files that exist
//! only in OneDrive or iCloud until something reads them. Also whether a
//! folder is read-only (TAG-7).

use std::collections::HashMap;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

/// Folders the system owns, skipped even when they aren't marked hidden.
const SYSTEM_FOLDERS: [&str; 9] = [
    "$RECYCLE.BIN",
    "RECYCLER",
    "System Volume Information",
    ".Trash",
    ".Trashes",
    ".Spotlight-V100",
    ".fseventsd",
    ".DocumentRevisions-V100",
    ".TemporaryItems",
];

/// Hidden or system: skipped entirely (LIB-7). Names starting with a dot
/// count as hidden on every platform.
pub(crate) fn is_skipped(name: &str, metadata: &Metadata) -> bool {
    name.starts_with('.')
        || SYSTEM_FOLDERS
            .iter()
            .any(|folder| folder.eq_ignore_ascii_case(name))
        || flags::hidden_or_system(metadata)
}

/// A file the system marks as having its contents in the cloud, not on disk.
/// Google Drive on Windows marks nothing: to know whether reading a file may
/// download it, ask [`is_cloud_only`]. This alone is for Delete and Clean up,
/// since Windows moves Drive's streamed files to the Recycle Bin (#162).
pub fn is_placeholder(metadata: &Metadata) -> bool {
    flags::placeholder(metadata)
}

/// Whether reading the file may download it (LIB-9): the system marks it as
/// in the cloud, or it's on Google Drive's streaming drive, which doesn't
/// say which files are here, and Seura hasn't read it since it started.
/// Reading even its first bytes would download it, so the scanner trusts its
/// extension.
pub fn is_cloud_only(path: &Path, metadata: &Metadata) -> bool {
    is_placeholder(metadata) || (is_streamed(path) && !READ.has(path, metadata))
}

/// As [`is_cloud_only`], for a file in a folder known to be on a streaming
/// drive or not, so a scan asks once per folder.
pub(crate) fn is_cloud_only_in(streamed: bool, path: &Path, metadata: &Metadata) -> bool {
    is_placeholder(metadata) || (streamed && !READ.has(path, metadata))
}

/// Notes that the whole file has just been read, so a streaming drive has it
/// on the computer. Forgotten when Seura closes: the drive may let go of it
/// at any time, without saying so.
pub fn mark_read(path: &Path) {
    if is_streamed(path)
        && let Ok(metadata) = std::fs::metadata(path)
    {
        READ.add(path, &metadata);
    }
}

/// The streamed files read since Seura started, each with the size and time
/// it had: one changed since, perhaps on another computer, is in the cloud.
static READ: LazyLock<ReadFiles> = LazyLock::new(ReadFiles::default);

#[derive(Default)]
struct ReadFiles(Mutex<HashMap<PathBuf, (u64, Option<SystemTime>)>>);

impl ReadFiles {
    fn add(&self, path: &Path, metadata: &Metadata) {
        self.0.lock().expect("read files lock").insert(
            path.to_path_buf(),
            (metadata.len(), metadata.modified().ok()),
        );
    }

    fn has(&self, path: &Path, metadata: &Metadata) -> bool {
        self.0.lock().expect("read files lock").get(path)
            == Some(&(metadata.len(), metadata.modified().ok()))
    }
}

/// Whether the path is on Google Drive's streaming drive on Windows. Drive
/// has a file system of its own, with nothing on a file to say whether it's
/// on the computer (#162). Always false on the Mac, where Drive's files are
/// marked as every service's are.
pub fn is_streamed(path: &Path) -> bool {
    drive::is_streamed(path)
}

#[cfg(target_os = "windows")]
mod flags {
    use std::fs::Metadata;
    use std::os::windows::fs::MetadataExt;

    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

    pub fn hidden_or_system(metadata: &Metadata) -> bool {
        metadata.file_attributes() & (HIDDEN | SYSTEM) != 0
    }

    pub fn placeholder(metadata: &Metadata) -> bool {
        metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }
}

#[cfg(target_os = "macos")]
mod flags {
    use std::fs::Metadata;
    use std::os::macos::fs::MetadataExt;

    /// `UF_HIDDEN`: hidden in Finder.
    const HIDDEN: u32 = 0x8000;
    /// `SF_DATALESS`: an iCloud file whose contents haven't been downloaded.
    const DATALESS: u32 = 0x4000_0000;

    pub fn hidden_or_system(metadata: &Metadata) -> bool {
        metadata.st_flags() & HIDDEN != 0
    }

    pub fn placeholder(metadata: &Metadata) -> bool {
        metadata.st_flags() & DATALESS != 0
    }
}

/// Other platforms aren't supported; this keeps the crate building there.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod flags {
    use std::fs::Metadata;

    pub fn hidden_or_system(_metadata: &Metadata) -> bool {
        false
    }

    pub fn placeholder(_metadata: &Metadata) -> bool {
        false
    }
}

/// Whether Seura may add files to the folder, such as the edit files beside
/// its photos. False in a read-only folder (TAG-7): one without permission
/// to write, or on a read-only drive. Checked without writing anything there
/// (CLAUDE.md rule 2). When the system doesn't say, the folder counts as
/// writable, and a failed save says otherwise.
pub(crate) fn can_add_files(folder: &Path) -> bool {
    access::can_add_files(folder)
}

/// A write failed because the folder or drive is read-only.
pub(crate) fn is_read_only_error(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}

#[cfg(target_os = "windows")]
mod access {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;

    /// The right to create a file in a folder.
    const FILE_ADD_FILE: u32 = 0x2;
    /// Needed to open a folder at all.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    /// Opens the folder asking for the right to add files: the system checks
    /// the folder's permissions and the drive, and nothing is created.
    pub fn can_add_files(folder: &Path) -> bool {
        match OpenOptions::new()
            .access_mode(FILE_ADD_FILE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(folder)
        {
            Ok(_) => true,
            Err(error) => !super::is_read_only_error(&error),
        }
    }
}

#[cfg(target_os = "macos")]
mod access {
    #![allow(unsafe_code, reason = "access is a C API")]

    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// Asks the system whether this process may write in the folder, which
    /// accounts for its permissions, ACLs, and a read-only drive.
    pub fn can_add_files(folder: &Path) -> bool {
        let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
            return true;
        };
        // SAFETY: `path` is a valid NUL-terminated string for the call.
        if unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0 {
            return true;
        }
        !super::is_read_only_error(&std::io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod access {
    use std::path::Path;

    pub fn can_add_files(_folder: &Path) -> bool {
        true
    }
}

/// Whether macOS refuses Seura when it moves this path's files to the
/// Trash: they're in a file provider's folder, `~/Library/CloudStorage`,
/// where OneDrive, Google Drive and Dropbox keep theirs. The installed app
/// was refused for downloaded OneDrive photos, signed or not (#112), so
/// Delete leaves them as they are and says why (the design session,
/// 2026-10-29). Never on Windows.
pub fn trash_refused(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
            return false;
        };
        let cloud_storage = home.join("Library").join("CloudStorage");
        path.canonicalize()
            .is_ok_and(|path| path.starts_with(&cloud_storage))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// Whether files on this path's drive can go to the Recycle Bin or Trash
/// (BRW-9). On Windows, only fixed drives have a Recycle Bin: on a USB stick
/// or a network share, the system deletes for good instead, and with the
/// prompts off, without asking (#115). So their photos are left out of
/// Delete, as in read-only folders, and the Trash refuses their files. A
/// drive whose type the system doesn't know counts as having none.
pub fn has_trash(path: &Path) -> bool {
    drive::has_trash(path)
}

#[cfg(target_os = "windows")]
mod drive {
    #![allow(unsafe_code, reason = "these are Win32 calls")]

    use std::path::Path;

    use windows::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
    };
    use windows::core::HSTRING;

    /// `DRIVE_FIXED`: a hard disk or SSD, inside or attached.
    const FIXED: u32 = 3;

    /// `FILE_SUPPORTS_REMOTE_STORAGE`: files may be kept somewhere else.
    const REMOTE_STORAGE: u32 = 0x100;

    pub fn has_trash(path: &Path) -> bool {
        // SAFETY: `root` is a NUL-terminated wide string.
        root(path).is_some_and(|root| unsafe { GetDriveTypeW(&root) == FIXED })
    }

    /// Asks the volume: Drive for desktop's settings name its drive letter
    /// only inside an undocumented binary value.
    pub fn is_streamed(path: &Path) -> bool {
        let Some(root) = root(path) else {
            return false;
        };
        let (mut label, mut system) = ([0u16; 261], [0u16; 261]);
        let mut flags = 0;
        // SAFETY: `root` is a NUL-terminated wide string, and each buffer is
        // writable for its whole length.
        let asked = unsafe {
            GetVolumeInformationW(
                &root,
                Some(&mut label),
                None,
                None,
                Some(&mut flags),
                Some(&mut system),
            )
        };
        asked.is_ok() && is_google_drive(&text(&label), &text(&system), flags)
    }

    /// Drive names its volume "Google Drive" and calls it FAT32, with a flag
    /// for remote storage that a real FAT32 drive never has. The label alone
    /// isn't enough: anyone can give a USB stick that name.
    pub(super) fn is_google_drive(label: &str, system: &str, flags: u32) -> bool {
        label.starts_with("Google Drive") && system == "FAT32" && flags & REMOTE_STORAGE != 0
    }

    /// The folder a drive is mounted on, such as `D:\`, `\\server\share\`,
    /// or a folder another drive is mounted in.
    fn root(path: &Path) -> Option<HSTRING> {
        let mut root = [0u16; 1024];
        // SAFETY: the path is a NUL-terminated wide string, and `root` is
        // writable for its whole length, which the call is given.
        unsafe { GetVolumePathNameW(&HSTRING::from(path), &mut root) }.ok()?;
        let end = root.iter().position(|&c| c == 0).unwrap_or(root.len());
        Some(HSTRING::from_wide(&root[..end]))
    }

    fn text(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }
}

/// On the Mac, the system call never deletes permanently: where there's no
/// Trash, it fails and the photo stays where it was.
#[cfg(not(target_os = "windows"))]
mod drive {
    use std::path::Path;

    pub fn has_trash(_path: &Path) -> bool {
        true
    }

    pub fn is_streamed(_path: &Path) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_drive_has_a_recycle_bin_or_trash() {
        assert!(has_trash(&std::env::temp_dir()));
    }

    #[test]
    fn an_ordinary_folder_isn_t_streamed_lib_9() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.jpg");
        std::fs::write(&photo, b"abc").unwrap();
        assert!(!is_streamed(&photo));
        assert!(!is_cloud_only(&photo, &photo.metadata().unwrap()));
    }

    #[test]
    fn a_streamed_photo_is_in_the_cloud_until_read_and_again_once_changed_lib_9() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.jpg");
        std::fs::write(&photo, b"abc").unwrap();
        let cloud = || is_cloud_only_in(true, &photo, &photo.metadata().unwrap());
        assert!(cloud());
        READ.add(&photo, &photo.metadata().unwrap());
        assert!(!cloud());
        std::fs::write(&photo, b"changed").unwrap();
        assert!(cloud());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn google_drive_is_known_by_its_volume_not_its_name_alone() {
        use drive::is_google_drive;
        assert!(is_google_drive("Google Drive", "FAT32", 0x106));
        // A USB stick someone named so, and a disk that isn't Drive's.
        assert!(!is_google_drive("Google Drive", "FAT32", 0x6));
        assert!(!is_google_drive("Storage", "NTFS", 0x03E7_2EFF));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn a_network_share_has_no_recycle_bin() {
        assert!(!has_trash(Path::new(r"\\localhost\no-such-share\photos")));
    }
}
