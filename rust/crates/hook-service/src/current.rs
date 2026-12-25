//! `<runtime>/current`, the link to the published copy every program of the kit is run from. It moves in one step: whoever
//! goes through it meanwhile is in the one copy or the other, and never finds nothing.

use std::fs;
use std::io;

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_copy_name;

const CURRENT: &str = "current";

fn beside(copy: &str, name: &str) -> String {
    let style = Style::native();
    jspath::join(style, &[&jspath::dirname(style, copy), name])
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

/// Puts `current` back when it is gone or leads nowhere, to the copy this service serves.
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
        lead(link, to)
    }

    pub fn remove(link: &str) {
        let _ = fs::remove_dir(link);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    #[test]
    fn whoever_reads_through_the_link_while_it_moves_always_finds_a_copy() {
        const MOVES: usize = 300;
        let dir = TempDir::new("current");
        let copies = ["aaa1111", "bbb2222"].map(|name| {
            dir.write(&format!("run time/{name}/bin/program"), name);
            dir.path(&format!("run time/{name}"))
        });
        point_at(&copies[0]).unwrap();
        let through = dir.path("run time/current/bin/program");
        let is_over = AtomicBool::new(false);
        let read = thread::scope(|scope| {
            let reader = scope.spawn(|| {
                let mut seen = [0usize; 2];
                while !is_over.load(Ordering::Relaxed) {
                    let text = fs::read_to_string(&through).unwrap_or_else(|error| format!("{error}"));
                    seen[["aaa1111", "bbb2222"].iter().position(|name| *name == text).unwrap_or_else(|| panic!("{text}"))] += 1;
                }
                seen
            });
            let moved = (0..MOVES).try_for_each(|turn| point_at(&copies[turn % copies.len()]));
            is_over.store(true, Ordering::Relaxed);
            moved.unwrap();
            reader.join().unwrap()
        });
        assert!(read.iter().all(|seen| *seen > 0), "{read:?}");
        assert_eq!(jspath::realpath(&dir.path("run time/current")), jspath::realpath(&copies[1]));
        assert_eq!(fs::read_dir(dir.path("run time")).unwrap().count(), 3, "nothing is left beside it");
    }

    #[test]
    fn a_link_that_is_gone_or_leads_nowhere_is_put_back_by_a_published_copy_alone() {
        let dir = TempDir::new("repair");
        for name in ["aaa1111", "bbb2222", "claude-kit"] {
            dir.write(&format!("{name}/file"), name);
        }
        let leads_to = || fs::read_to_string(dir.path("current/file")).unwrap_or_default();
        repair(&dir.path("claude-kit"));
        assert_eq!(leads_to(), "", "a checkout is no published copy");
        repair(&dir.path("aaa1111"));
        assert_eq!(leads_to(), "aaa1111");
        repair(&dir.path("bbb2222"));
        assert_eq!(leads_to(), "aaa1111", "a good link is left alone");
        fs::remove_dir_all(dir.path("aaa1111")).unwrap();
        repair(&dir.path("bbb2222"));
        assert_eq!(leads_to(), "bbb2222");
        assert!(point_at(&dir.path("claude-kit")).is_err() && point_at(&dir.path("ccc3333")).is_err());
    }
}
