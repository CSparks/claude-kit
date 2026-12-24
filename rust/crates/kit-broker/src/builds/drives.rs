//! Which drive a path sits on, and how full that drive is (scripts/build-sweep/drives.mjs).

use kit_base::jspath::{self, Style};

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// The drive letter on Windows (`E:`), the mount point elsewhere.
    pub id: String,
    pub total: f64,
    pub free: f64,
}

/// The real path of the nearest existing folder at or above `path`.
fn nearest_real(cwd: &str, path: &str) -> Option<String> {
    let style = Style::native();
    let mut at = jspath::resolve(style, cwd, &[path]);
    loop {
        if let Some(real) = jspath::realpath(&at) {
            return Some(real);
        }
        let up = jspath::dirname(style, &at);
        if up == at {
            return None;
        }
        at = up;
    }
}

#[cfg(windows)]
fn id_of(real: &str) -> Option<String> {
    let bytes = real.as_bytes();
    if bytes.get(1) == Some(&b':') {
        return Some(real.get(..2)?.to_uppercase());
    }
    // A share's root is `\\server\share`.
    let parts: Vec<&str> = real.strip_prefix("\\\\")?.split('\\').take(2).collect();
    Some(format!("\\\\{}", parts.join("\\")).to_uppercase())
}

#[cfg(windows)]
fn room(real: &str) -> Option<(f64, f64)> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(path: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    // The call takes a folder: a file is asked for by the folder holding it.
    let folder = if std::path::Path::new(real).is_dir() { real.to_string() } else { jspath::dirname(Style::Win32, real) };
    let wide: Vec<u16> = std::ffi::OsStr::new(&folder).encode_wide().chain(Some(0)).collect();
    let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `wide` ends in a zero and the three pointers are to live u64 values.
    let done = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free) };
    (done != 0).then_some((total as f64, available as f64))
}

/// The highest folder still on the same device; macOS's data volume counts as the startup drive.
#[cfg(unix)]
fn id_of(real: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let device = |path: &str| std::fs::metadata(path).ok().map(|m| m.dev());
    let own = device(real)?;
    if cfg!(target_os = "macos") && device("/System/Volumes/Data") == Some(own) {
        return Some("/".to_string());
    }
    let mut at = real.to_string();
    loop {
        let up = jspath::dirname(Style::Posix, &at);
        if up == at || device(&up)? != own {
            return Some(at);
        }
        at = up;
    }
}

#[cfg(unix)]
fn room(real: &str) -> Option<(f64, f64)> {
    let path = std::ffi::CString::new(real).ok()?;
    // SAFETY: an all-zero statvfs is a valid value for the call to fill.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a zero-ended string and `stats` is live.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    let block = stats.f_frsize as f64;
    Some((stats.f_blocks as f64 * block, stats.f_bavail as f64 * block))
}

/// A path that does not exist is judged by its nearest existing parent; None when the drive cannot be read.
pub fn drive_of(cwd: &str, path: &str) -> Option<Drive> {
    let real = nearest_real(cwd, path)?;
    let (total, free) = room(&real)?;
    Some(Drive { id: id_of(&real)?, total, free })
}
