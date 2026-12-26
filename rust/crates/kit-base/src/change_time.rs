//! When a file last changed as the file system itself records it: the status-change time on Unix, NTFS `ChangeTime` on
//! Windows. A program that dates a file (`cp -p`, `touch -d`, tar, git tools) does not set it back.

use std::path::Path;

/// The later of the path's own change and, for a link, its target's, in Unix milliseconds. None when either cannot be
/// read, which proves nothing about the file.
pub fn changed_ms(path: &Path) -> Option<f64> {
    let own = one(path, false)?;
    if std::fs::symlink_metadata(path).ok()?.file_type().is_symlink() {
        return Some(own.max(one(path, true)?));
    }
    Some(own)
}

#[cfg(unix)]
fn one(path: &Path, follow: bool) -> Option<f64> {
    use std::os::unix::fs::MetadataExt;
    let meta = if follow { std::fs::metadata(path) } else { std::fs::symlink_metadata(path) }.ok()?;
    Some(meta.ctime() as f64 * 1000.0 + meta.ctime_nsec() as f64 / 1e6)
}

#[cfg(windows)]
fn one(path: &Path, follow: bool) -> Option<f64> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES,
    };

    /// 1601 to 1970 in the 100 ns steps the system counts.
    const EPOCH_STEPS: i64 = 116_444_736_000_000_000;
    const STEPS_PER_MS: f64 = 10_000.0;

    let link = if follow { 0 } else { FILE_FLAG_OPEN_REPARSE_POINT };
    let file = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | link).open(path).ok()?;
    // SAFETY: the structure is plain integers, for which zero is a value.
    let mut info: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
    let size = u32::try_from(std::mem::size_of::<FILE_BASIC_INFO>()).ok()?;
    // SAFETY: the handle is open and the pointer and size describe `info`, which outlives the call.
    let is_read = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileBasicInfo, std::ptr::from_mut(&mut info).cast(), size) };
    (is_read != 0 && info.ChangeTime > 0).then(|| (info.ChangeTime - EPOCH_STEPS) as f64 / STEPS_PER_MS)
}
