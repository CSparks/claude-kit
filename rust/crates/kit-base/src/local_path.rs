//! Is a path on a local drive, judged by its text alone and so before any file call: opening a network or device path
//! can reach another machine.
//!
//! A path out of a tool's input, a prompt, a transcript, a command line or an option goes through [`LocalPath::of`], and
//! only the [`LocalPath`] it gives reads the disk. The text that was judged is the text that is opened.

use std::fmt;
use std::fs::{self, DirEntry, File, Metadata};
use std::io;
use std::path::Path;

use crate::jspath::{self, Style};

/// Win32: only `X:\...` or `X:/...`, so every share, device and object-manager spelling is refused. Posix: an absolute
/// path that does not start with `//`.
pub fn is_local(path: &str, style: Style) -> bool {
    match style {
        Style::Win32 => matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()),
        _ => path.starts_with('/') && !path.starts_with("//"),
    }
}

/// `\\`, `//` in any mix, or `\??\`: a share, a device or a name of the object manager.
fn leaves_the_drives(raw: &str) -> bool {
    let slashed = jspath::slashed(raw);
    slashed.starts_with("//") || slashed.starts_with("/??/")
}

fn judged(raw: &str, cwd: &str, style: Style) -> Option<String> {
    if raw.is_empty() || leaves_the_drives(raw) || !is_local(cwd, style) {
        return None;
    }
    Some(jspath::resolve(style, cwd, &[raw])).filter(|full| is_local(full, style))
}

/// A full path on a local drive. [`LocalPath::of`] is the one way to make it from a text.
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
        is_local(raw, Style::native()).then(|| LocalPath(jspath::resolve(Style::native(), raw, &[])))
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
        Path::new(&self.0).exists()
    }

    pub fn is_file(&self) -> bool {
        Path::new(&self.0).is_file()
    }

    pub fn is_dir(&self) -> bool {
        Path::new(&self.0).is_dir()
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        fs::metadata(&self.0)
    }

    /// Of a link itself.
    pub fn symlink_metadata(&self) -> io::Result<Metadata> {
        fs::symlink_metadata(&self.0)
    }

    pub fn open(&self) -> io::Result<File> {
        File::open(&self.0)
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        fs::read(&self.0)
    }

    /// An error for a file that is no UTF-8.
    pub fn read_text(&self) -> io::Result<String> {
        fs::read_to_string(&self.0)
    }

    /// The entries of the folder that can be read.
    pub fn entries(&self) -> io::Result<impl Iterator<Item = DirEntry>> {
        Ok(fs::read_dir(&self.0)?.flatten())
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
        for (raw, full) in [("a/b", r"D:\x\a\b"), (r"C:\a\..\b", r"C:\b"), ("/a", r"D:\a"), ("../../../a", r"D:\a"), ("D:a", r"D:\x\a"), (".", r"D:\x")] {
            assert_eq!(judged(raw, r"D:\x", Style::Win32).as_deref(), Some(full), "{raw}");
        }
        for raw in ELSEWHERE.into_iter().chain([""]) {
            assert_eq!(judged(raw, r"D:\x", Style::Win32), None, "{raw}");
        }
        for cwd in [r"\\host\share", "x", ""] {
            assert_eq!(judged("a", cwd, Style::Win32), None, "from {cwd}");
        }
        assert_eq!(judged("../b", "/a", Style::Posix).as_deref(), Some("/b"));
        assert_eq!(judged("//host/b", "/a", Style::Posix), None);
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
