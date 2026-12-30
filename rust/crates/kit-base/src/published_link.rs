//! The folder links of the published kit. `<runtime>/current` leads to the published copy every program of the kit is run from
//! and moves in one step: whoever goes through it meanwhile is in the one copy or the other, and never finds nothing.

use std::fs;
use std::io;

use crate::jspath::{self, Style};
use crate::runtime_path::is_sealed_copy_name;

pub const CURRENT: &str = "current";

fn beside(copy: &str, name: &str) -> String {
    let style = Style::native();
    jspath::join(style, &[&jspath::dirname(style, copy), name])
}

/// Makes the folder link `link`, which is not there yet, lead to the absolute path `to`.
pub fn make(link: &str, to: &str) -> io::Result<()> {
    link::make(link, &jspath::resolve(Style::native(), to, &[]))
}

/// The sha of the copy the `current` of the folder `runtime` leads to, "" when it leads nowhere.
pub fn current_sha(runtime: &str) -> String {
    let style = Style::native();
    jspath::realpath(&jspath::join(style, &[runtime, CURRENT])).map_or_else(String::new, |copy| jspath::basename(style, &copy).to_string())
}

/// Makes the `current` beside the published `copy` lead to it.
pub fn point_at(copy: &str) -> io::Result<()> {
    let copy = jspath::realpath(copy).ok_or_else(|| io::Error::other(format!("there is no {copy}")))?;
    if !is_sealed_copy_name(jspath::basename(Style::native(), &copy)) {
        return Err(io::Error::other(format!("{copy} is no published copy")));
    }
    let current = beside(&copy, CURRENT);
    if cfg!(windows) && fs::symlink_metadata(&current).is_ok() {
        return link::lead(&current, &copy);
    }
    let fresh = beside(&copy, &format!("{CURRENT}.{}", std::process::id()));
    link::make(&fresh, &copy).and_then(|()| fs::rename(&fresh, &current)).inspect_err(|_| link::remove(&fresh))
}

/// Puts `current` back when it is gone or leads nowhere, to the published copy `root`.
pub fn repair(root: &str) {
    let is_copy = is_sealed_copy_name(jspath::basename(Style::native(), root));
    if is_copy && fs::metadata(beside(root, CURRENT)).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        // The next look tries again.
        let _ = point_at(root);
    }
}

#[cfg(unix)]
mod link {
    use std::io;

    pub fn make(link: &str, to: &str) -> io::Result<()> {
        std::os::unix::fs::symlink(to, link)
    }

    pub fn lead(link: &str, to: &str) -> io::Result<()> {
        make(link, to)
    }

    pub fn remove(link: &str) {
        let _ = std::fs::remove_file(link);
    }
}

/// A junction: any user may make one, and Windows replaces where it leads in one write.
#[cfg(windows)]
mod link {
    use std::fs::{self, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;

    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    use windows_sys::Win32::System::SystemServices::IO_REPARSE_TAG_MOUNT_POINT;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    /// The four numbers before the names.
    const NUMBERS: usize = 8;
    const ZERO: usize = 2;

    /// The REPARSE_DATA_BUFFER of a junction: the path the system follows, then the one it shows.
    fn data(to: &str) -> io::Result<Vec<u8>> {
        let long = |_| io::Error::other(format!("the path {to} is too long for a link"));
        let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let (followed, shown) = (wide(&format!("\\??\\{to}")), wide(to));
        let shown_at = followed.len() + ZERO;
        let length = NUMBERS + shown_at + shown.len() + ZERO;
        let mut data = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
        for number in [length, 0, 0, followed.len(), shown_at, shown.len()] {
            data.extend(u16::try_from(number).map_err(long)?.to_le_bytes());
        }
        for name in [followed, shown] {
            data.extend(name);
            data.extend([0; ZERO]);
        }
        Ok(data)
    }

    pub fn lead(link: &str, to: &str) -> io::Result<()> {
        let data = data(to)?;
        let size = u32::try_from(data.len()).map_err(io::Error::other)?;
        let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
        let file = OpenOptions::new().write(true).custom_flags(flags).open(link)?;
        let mut returned = 0;
        // SAFETY: the pointer and size describe `data`, which outlives the call, and the handle is open.
        let is_set = unsafe { DeviceIoControl(file.as_raw_handle(), FSCTL_SET_REPARSE_POINT, data.as_ptr().cast(), size, null_mut(), 0, &mut returned, null_mut()) };
        if is_set == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    pub fn make(link: &str, to: &str) -> io::Result<()> {
        fs::create_dir(link)?;
        lead(link, to).inspect_err(|_| remove(link))
    }

    pub fn remove(link: &str) {
        let _ = fs::remove_dir(link);
    }
}

#[cfg(test)]
#[path = "published_link_tests.rs"]
mod tests;
