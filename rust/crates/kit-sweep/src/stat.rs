//! What the file system says of one path, a link itself and not what it leads to, and the entries of a folder.

use kit_base::jspath::{self, Style};

#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    /// How many names the file has.
    pub links: u64,
    /// The file's number on its drive.
    pub id: u64,
    /// Milliseconds since 1970, as Node computes them.
    pub modified_ms: f64,
    pub accessed_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub is_link: bool,
}

const NANOS_PER_MS: f64 = 1e6;
const MS_PER_SECOND: f64 = 1e3;

pub fn join(dir: &str, name: &str) -> String {
    jspath::join(Style::native(), &[dir, name])
}

/// `path` with the separator that starts a name below it.
pub fn beneath(path: &str) -> String {
    format!("{path}{}", Style::native().sep())
}

pub fn exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

fn link_size(path: &str) -> u64 {
    std::fs::read_link(path).map_or(0, |to| to.to_string_lossy().trim_start_matches(r"\\?\").len() as u64)
}

#[cfg(windows)]
pub fn stat(path: &str) -> Option<Stat> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    };

    /// 1601 to 1970 in the 100 ns steps the system counts.
    const EPOCH_STEPS: i64 = 116_444_736_000_000_000;
    const STEPS_PER_SECOND: i64 = 10_000_000;
    const NANOS_PER_STEP: i64 = 100;

    let ms = |time: FILETIME| {
        let steps = ((i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)) - EPOCH_STEPS;
        steps.div_euclid(STEPS_PER_SECOND) as f64 * MS_PER_SECOND + (steps.rem_euclid(STEPS_PER_SECOND) * NANOS_PER_STEP) as f64 / NANOS_PER_MS
    };
    let opened = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path);
    let Ok(file) = opened else { return by_folder(path) };
    // SAFETY: the structure is plain integers, for which zero is a value.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open and `info` outlives the call that fills it.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return by_folder(path);
    }
    let has = |flag: u32| info.dwFileAttributes & flag != 0;
    // Other marks than a link's stand on ordinary files too, as those of a cloud folder.
    let is_link = has(FILE_ATTRIBUTE_REPARSE_POINT) && std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    Some(Stat {
        is_dir: has(FILE_ATTRIBUTE_DIRECTORY) && !is_link,
        is_link,
        size: if is_link { link_size(path) } else { (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow) },
        links: u64::from(info.nNumberOfLinks),
        id: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        modified_ms: ms(info.ftLastWriteTime),
        accessed_ms: ms(info.ftLastAccessTime),
    })
}

/// A file closed to every open is read from its folder's list, which does not tell its number or its other names.
#[cfg(windows)]
fn by_folder(path: &str) -> Option<Stat> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let ms = |time: std::io::Result<std::time::SystemTime>| {
        let since = time.ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
        since.as_secs() as f64 * MS_PER_SECOND + f64::from(since.subsec_nanos()) / NANOS_PER_MS
    };
    let is_link = meta.file_type().is_symlink();
    Some(Stat { is_dir: meta.is_dir(), is_link, size: meta.len(), links: 1, id: 0, modified_ms: ms(meta.modified()), accessed_ms: ms(meta.accessed()) })
}

#[cfg(unix)]
pub fn stat(path: &str) -> Option<Stat> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).ok()?;
    let ms = |seconds: i64, nanos: i64| seconds as f64 * MS_PER_SECOND + nanos as f64 / NANOS_PER_MS;
    let is_link = meta.file_type().is_symlink();
    Some(Stat {
        is_dir: meta.is_dir(),
        is_link,
        size: if is_link { link_size(path) } else { meta.len() },
        links: meta.nlink(),
        id: meta.ino(),
        modified_ms: ms(meta.mtime(), meta.mtime_nsec()),
        accessed_ms: ms(meta.atime(), meta.atime_nsec()),
    })
}

pub fn is_folder(path: &str) -> bool {
    stat(path).is_some_and(|stat| stat.is_dir)
}

/// The entries of a folder, `None` when it cannot be read: in the file system's order on Windows and by name elsewhere, as
/// Node lists them.
pub fn listed(dir: &str) -> Option<Vec<Entry>> {
    read_entries(dir, true)
}

fn read_entries(dir: &str, strict: bool) -> Option<Vec<Entry>> {
    collect_entries(std::fs::read_dir(dir).ok()?, strict)
}

fn collect_entries(entries: impl Iterator<Item = std::io::Result<std::fs::DirEntry>>, strict: bool) -> Option<Vec<Entry>> {
    let describe = |entry: std::fs::DirEntry| {
        let kind = entry.file_type().ok()?;
        Some(Entry { name: entry.file_name().into_string().ok()?, is_dir: kind.is_dir(), is_link: kind.is_symlink() })
    };
    let mut found = Vec::new();
    for entry in entries {
        match entry.ok().and_then(describe) {
            Some(entry) => found.push(entry),
            None if strict => return None,
            None => continue,
        }
    }
    if !cfg!(windows) {
        found.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Some(found)
}

/// Best-effort discovery. Safety checks use listed() to require a complete result.
pub fn entries(dir: &str) -> Vec<Entry> {
    read_entries(dir, false).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_keeps_readable_entries_after_an_error() {
        let failed = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let entries = std::iter::once(Err(failed)).chain(std::fs::read_dir(env!("CARGO_MANIFEST_DIR")).unwrap());
        assert!(collect_entries(entries, false).unwrap_or_default().iter().any(|entry| entry.name == "Cargo.toml"));
    }

    #[test]
    fn one_unreadable_entry_invalidates_a_directory() {
        let failed = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(collect_entries(std::iter::once(Err(failed)), true).is_none());
    }
}
