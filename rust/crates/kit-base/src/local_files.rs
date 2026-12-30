//! File calls on a path held as text: each judges the path as a [`LocalPath`] and lets that open it, so nothing off the local
//! drives is reached, by the path itself or by a link on its way. A text that was judged once keeps no trace of it; here it
//! is judged where it is opened.

use std::fs::{DirEntry, File, Metadata};
use std::io;

use crate::jspath::Style;
use crate::local_path::{asked, is_local, LocalPath};

fn local(path: &str) -> io::Result<LocalPath> {
    LocalPath::full(path).ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, format!("'{path}' is no full path on a local drive")))
}

pub fn read(path: &str) -> io::Result<Vec<u8>> {
    local(path)?.read()
}

pub fn open(path: &str) -> io::Result<File> {
    local(path)?.open()
}

pub fn metadata(path: &str) -> io::Result<Metadata> {
    local(path)?.metadata()
}

/// An error for a file that is no UTF-8.
pub fn read_text(path: &str) -> io::Result<String> {
    local(path)?.read_text()
}

/// What stands at a full path: a guard is told of `a.` what Windows would open for it.
fn found(path: &str) -> Option<Metadata> {
    std::fs::metadata(is_local(path, Style::native()).then(|| asked(path)).flatten()?).ok()
}

pub fn exists(path: &str) -> bool {
    found(path).is_some()
}

pub fn is_dir(path: &str) -> bool {
    found(path).is_some_and(|found| found.is_dir())
}

pub fn is_file(path: &str) -> bool {
    found(path).is_some_and(|found| found.is_file())
}

/// The entries of a folder that can be read.
pub fn entries(dir: &str) -> io::Result<impl Iterator<Item = DirEntry>> {
    local(dir)?.entries()
}

/// The path with its links followed; None where it does not exist or a link leads off the local drives.
pub fn real(path: &str) -> Option<String> {
    Some(local(path).ok()?.real()?.to_string())
}

/// The folder a program may be started in: `dir` where no link on the way leads off the local drives.
pub fn stays_local(dir: &str) -> bool {
    local(dir).is_ok_and(|dir| dir.stays_local())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jspath;

    #[cfg(windows)]
    #[test]
    fn a_name_windows_reads_otherwise_is_told_of_and_never_opened() {
        let here = env!("CARGO_MANIFEST_DIR");
        for odd in [format!("{here}/Cargo.toml."), format!("{here}/src./lib.rs")] {
            assert!(is_file(&odd) && read(&odd).is_err() && jspath::nearest_real(&odd) == jspath::realpath(&odd).unwrap(), "{odd}");
            assert!(!odd.ends_with('.') || jspath::realpath(&odd) == jspath::realpath(odd.trim_end_matches('.')));
        }
        let unborn = jspath::nearest_real(&format!("{here}/src./none/a.rs"));
        assert_eq!(unborn, format!("{}\\none\\a.rs", jspath::realpath(&format!("{here}/src")).unwrap()));
        for device in [format!("{here}/nul"), "C:/con".to_string()] {
            assert!(!exists(&device) && jspath::realpath(&device).is_none(), "{device}");
        }
    }

    #[test]
    fn a_path_is_judged_where_it_is_opened() {
        let here = env!("CARGO_MANIFEST_DIR");
        let manifest = format!("{here}/Cargo.toml");
        assert!(exists(&manifest) && read(&manifest).is_ok() && open(&manifest).is_ok() && stays_local(here));
        assert!(entries(here).unwrap().any(|entry| entry.file_name() == "src") && real(here).is_some());
        assert!(is_file(&manifest) && !is_dir(&manifest) && is_dir(here) && !is_file(here) && read_text(&manifest).is_ok());
        for far in ["//host", "//host/share/a", r"\\host\share\a", "src", ""] {
            assert!(!exists(far) && !is_dir(far) && !is_file(far) && real(far).is_none() && !stays_local(far), "{far}");
            assert_eq!(read(far).unwrap_err().kind(), io::ErrorKind::PermissionDenied, "{far}");
            assert!(open(far).is_err() && entries(far).is_err(), "{far}");
        }
    }
}
