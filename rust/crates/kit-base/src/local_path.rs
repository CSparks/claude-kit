//! Is a path on a local drive, judged by its text alone and so before any file call: opening a network or device path
//! can reach another machine.
//!
//! A path out of a tool's input, a prompt, a transcript, a command line or an option goes through [`LocalPath::of`], and
//! only the [`LocalPath`] it gives reads the disk. The text that was judged is the text that is opened.

pub mod device_name;
mod links;
pub(crate) mod mapped;

use std::cell::Cell;
use std::fmt;
use std::fs::{self, DirEntry, File, Metadata};
use std::io;

use self::device_name::is_device_name;
use crate::jspath::{self, Style};

/// `C:`.
const DRIVE_LENGTH: usize = 2;

thread_local! {
    static WALKS: Cell<u32> = const { Cell::new(0) };
}

/// How many paths this thread has walked so far, one for each file call here and in `local_files`: the cost of a check that
/// no load of the machine changes, for its test.
pub fn walks() -> u32 {
    WALKS.get()
}

/// Win32: only `X:\...` or `X:/...`, so every share, device and object-manager spelling is refused; a letter the user mapped
/// to a share is his local drive. Posix: an absolute path that does not start with `//`.
pub fn is_local(path: &str, style: Style) -> bool {
    match style {
        Style::Win32 => matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()),
        _ => path.starts_with('/') && !path.starts_with("//"),
    }
}

/// `\\`, `//` in any mix, or `\??\`: a share, a device or a name of the object manager.
pub fn leaves_the_drives(raw: &str) -> bool {
    let slashed = jspath::slashed(raw);
    slashed.starts_with("//") || slashed.starts_with("/??/")
}

/// Whether Windows opens a part of the path as something else than the file of that name: it drops a space or a dot at the
/// end, reads a colon as a stream or a drive, and a device's name as the device.
fn is_read_otherwise(path: &str) -> bool {
    let below_drive = if is_local(path, Style::Win32) { &path[DRIVE_LENGTH..] } else { path };
    let mut parts = below_drive.split(['/', '\\']).filter(|part| !matches!(*part, "." | ".."));
    parts.any(|part| part.ends_with([' ', '.']) || part.contains(':') || is_device_name(part))
}

/// `raw` in full, seen from `cwd`. What the system would read otherwise than it is written is refused, never interpreted.
fn judged(raw: &str, cwd: &str, style: Style) -> Option<String> {
    if raw.is_empty() || leaves_the_drives(raw) {
        return None;
    }
    let full = jspath::resolve(style, cwd, &[raw]);
    let refused = match style {
        Style::Win32 => is_read_otherwise(raw) || is_read_otherwise(&full),
        // Reading a device may never end.
        Style::Posix => ["/dev/", "/proc/"].iter().any(|folder| full.starts_with(folder)),
    };
    (!refused && is_local(&full, style)).then_some(full)
}

/// Whether a link on the way to `path`, a full one of a local drive, leads off the drives or may not be read: what the path
/// holds cannot be told, which a guard must not take for nothing.
pub fn leads_away(path: &str) -> bool {
    is_local(path, Style::native()) && links::check(path, true).is_err_and(|why| why.kind() == io::ErrorKind::PermissionDenied)
}

/// The full path whose true name the system may be asked for, a relative one seen from this program's folder; None for
/// one that leads off the local drives, by its text or by a link on the way, and for a device.
pub(crate) fn asked(raw: &str) -> Option<String> {
    let style = Style::native();
    if raw.is_empty() || leaves_the_drives(raw) {
        return None;
    }
    let from = if jspath::is_absolute(style, raw) { String::new() } else { std::env::current_dir().ok()?.to_str()?.to_string() };
    let full = jspath::resolve(style, &from, &[raw]);
    let is_device = style == Style::Win32 && full.split('\\').any(is_device_name);
    (is_local(&full, style) && !is_device && links::check(&full, true).is_ok()).then_some(full)
}

/// A full path on a local drive that names a file by the name it is stored under, and no device. [`LocalPath::of`] and
/// [`LocalPath::full`] are the ways to make it from a text. Its file functions first walk the links on the way and fail at
/// one that leads off the local drives or cannot be told.
///
/// It guards against a text (a prompt, a file, a web page, a cloned repo) that names a path elsewhere. It does not guard
/// against a program of the same user that swaps a link between the walk and the opening.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalPath(String);

impl LocalPath {
    /// `raw` in full, seen from the folder `cwd`; None for an empty text and for one that names anything but a file of a
    /// local drive. Nothing is asked of the disk.
    pub fn of(raw: &str, cwd: &str) -> Option<LocalPath> {
        judged(raw, cwd, Style::native()).map(LocalPath)
    }

    /// `raw` where it is a full path itself.
    pub fn full(raw: &str) -> Option<LocalPath> {
        is_local(raw, Style::native()).then(|| LocalPath::of(raw, raw)).flatten()
    }

    /// Whether no link on the way leads off the local drives.
    pub fn stays_local(&self) -> bool {
        self.walked().is_ok()
    }

    /// The path, once no link on the way leads off the local drives.
    fn walked(&self) -> io::Result<&str> {
        links::check(&self.0, true)?;
        Ok(&self.0)
    }

    /// `below` seen from this folder, judged as any other text.
    pub fn join(&self, below: &str) -> Option<LocalPath> {
        LocalPath::of(below, &self.0)
    }

    /// The folder it is in; None for a drive's root.
    pub fn parent(&self) -> Option<LocalPath> {
        let folder = jspath::dirname(Style::native(), &self.0);
        (folder != self.0).then_some(LocalPath(folder))
    }

    /// The path with its links followed; None where it does not exist or a link leads off the local drives.
    pub fn real(&self) -> Option<LocalPath> {
        LocalPath::full(&jspath::realpath(&self.0)?)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    /// Without its folder.
    pub fn name(&self) -> &str {
        jspath::basename(Style::native(), &self.0)
    }

    pub fn exists(&self) -> bool {
        self.metadata().is_ok()
    }

    pub fn is_file(&self) -> bool {
        self.metadata().is_ok_and(|found| found.is_file())
    }

    pub fn is_dir(&self) -> bool {
        self.metadata().is_ok_and(|found| found.is_dir())
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        fs::metadata(self.walked()?)
    }

    /// Of a link itself.
    pub fn symlink_metadata(&self) -> io::Result<Metadata> {
        links::check(&self.0, false)?;
        fs::symlink_metadata(&self.0)
    }

    pub fn open(&self) -> io::Result<File> {
        File::open(self.walked()?)
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        fs::read(self.walked()?)
    }

    /// An error for a file that is no UTF-8.
    pub fn read_text(&self) -> io::Result<String> {
        fs::read_to_string(self.walked()?)
    }

    /// The entries of the folder that can be read.
    pub fn entries(&self) -> io::Result<impl Iterator<Item = DirEntry>> {
        Ok(fs::read_dir(self.walked()?)?.flatten())
    }
}

impl fmt::Display for LocalPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every spelling that reaches past the local drives of Windows.
    const ELSEWHERE: [&str; 10] = [
        r"\\host\share\a",
        "//host/share/a",
        r"\/host\share",
        r"/\host/share",
        r"\??\UNC\host\share\a.jsonl",
        "/??/UNC/host/share/a.jsonl",
        r"\??\C:\a",
        r"\\?\C:\a",
        r"\\?\UNC\host\share\a",
        r"\\.\pipe\a",
    ];

    #[test]
    fn only_a_drive_path_is_local_on_windows() {
        for local in [r"C:\a\b.jsonl", "d:/a", r"C:\Users\SOMEON~1\AppData\a.output"] {
            assert!(is_local(local, Style::Win32), "{local}");
        }
        for other in ELSEWHERE.into_iter().chain([r"\a", "/a", "C:a", "a", ""]) {
            assert!(!is_local(other, Style::Win32), "{other}");
        }
    }

    #[test]
    fn an_absolute_path_is_local_on_posix() {
        assert!(is_local("/home/a", Style::Posix));
        for other in ["//host/a", "a/b", r"C:\a", ""] {
            assert!(!is_local(other, Style::Posix), "{other}");
        }
    }

    #[test]
    fn a_text_is_resolved_once_and_refused_when_it_leaves_the_drives() {
        for (raw, full) in [("a/b", r"D:\x\a\b"), (r"C:\a\..\b", r"C:\b"), ("/a", r"D:\a"), ("../../../a", r"D:\a"), (".", r"D:\x"), ("./.a..b", r"D:\x\.a..b")] {
            assert_eq!(judged(raw, r"D:\x", Style::Win32).as_deref(), Some(full), "{raw}");
        }
        for raw in ELSEWHERE.into_iter().chain([""]) {
            assert_eq!(judged(raw, r"D:\x", Style::Win32), None, "{raw}");
        }
        for raw in ["NUL", "a/con.txt", r"C:\a\COM1 \b", "a/lpt\u{b2}:x", "a.", "a /b", "a/...", "a./../b", "a:b", "D:a", r"C:\a:b\..\c", "C:"] {
            assert_eq!(judged(raw, r"D:\x", Style::Win32), None, "{raw}");
            assert!(judged(raw, "/x", Style::Posix).is_some(), "{raw}");
        }
        assert!(LocalPath::full(r"C:\a\nul.txt").is_none() && LocalPath::full("a").is_none());
        for cwd in [r"\\host\share", "x", ""] {
            assert_eq!(judged("a", cwd, Style::Win32), None, "from {cwd}");
        }
        assert_eq!(judged("../b", "/a", Style::Posix).as_deref(), Some("/b"));
        for raw in ["//host/b", "/dev/zero", "../proc/self/mem"] {
            assert_eq!(judged(raw, "/a", Style::Posix), None, "{raw}");
        }
    }

    #[test]
    fn a_path_made_from_another_is_judged_again() {
        let folder = std::env::temp_dir();
        let folder = LocalPath::full(folder.to_str().expect("a text")).expect("a local folder");
        assert!(folder.is_dir() && folder.join("a/..").as_ref() == Some(&folder));
        assert_eq!(folder.join("a").and_then(|a| a.parent()), Some(folder.clone()));
        assert!(folder.join("//host/share").is_none() && folder.join(r"\??\UNC\host\share").is_none_or(|_| !cfg!(windows)));
        assert!(folder.join("kit-no-such-file").is_some_and(|none| !none.exists() && none.real().is_none() && none.read_text().is_err()));
    }
}
