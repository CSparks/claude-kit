//! File calls on a path held as text: each judges the path as a [`LocalPath`] and lets that open it, so nothing off the local
//! drives is reached, by the path itself or by a link on its way. A text that was judged once keeps no trace of it; here it
//! is judged where it is opened.

use std::fs::{DirEntry, File, Metadata};
use std::io;

use crate::local_path::LocalPath;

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

pub fn exists(path: &str) -> bool {
    metadata(path).is_ok()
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

    #[test]
    fn a_path_is_judged_where_it_is_opened() {
        let here = env!("CARGO_MANIFEST_DIR");
        let manifest = format!("{here}/Cargo.toml");
        assert!(exists(&manifest) && read(&manifest).is_ok() && open(&manifest).is_ok() && stays_local(here));
        assert!(entries(here).unwrap().any(|entry| entry.file_name() == "src") && real(here).is_some());
        for far in ["//host", "//host/share/a", r"\\host\share\a", "src", ""] {
            assert!(!exists(far) && real(far).is_none() && !stays_local(far), "{far}");
            assert_eq!(read(far).unwrap_err().kind(), io::ErrorKind::PermissionDenied, "{far}");
            assert!(open(far).is_err() && entries(far).is_err(), "{far}");
        }
    }
}
