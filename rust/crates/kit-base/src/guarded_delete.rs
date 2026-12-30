//! Deleting a folder that has to lie beneath one the caller has checked. A link on the way there leads out of it, so any link
//! below the checked folder refuses the delete.

use std::fs;
use std::io;
use std::path::{Component, Path};

/// Whether `path` is a folder itself: no symbolic link, junction or other reparse point.
pub fn is_plain_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !is_link(&meta))
}

#[cfg(windows)]
fn is_link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn refused(folder: &Path, why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("{} is not deleted: {why}", folder.display()))
}

/// Checks that `folder` is plain, lies beneath `root` and is reached from there by plain folders alone. `root` may itself be
/// reached by links.
fn check(root: &Path, folder: &Path) -> io::Result<()> {
    let below = folder.strip_prefix(root).map_err(|_| refused(folder, "it is outside the checked folder"))?;
    let mut at = root.to_path_buf();
    for part in below.components() {
        let Component::Normal(name) = part else { return Err(refused(folder, "its path has a step that is no name")) };
        at.push(name);
        if !is_plain_folder(&at) {
            return Err(refused(folder, "a link, or no folder, is on its path"));
        }
    }
    let (real_root, real) = (fs::canonicalize(root)?, fs::canonicalize(folder)?);
    if real == real_root || !real.starts_with(&real_root) {
        return Err(refused(folder, "it resolves to a place outside the checked folder"));
    }
    Ok(())
}

/// Deletes `folder` and what it holds, checked against `root` right before. A link inside it is removed, not followed.
pub fn remove_folder_beneath(root: &Path, folder: &Path) -> io::Result<()> {
    check(root, folder)?;
    fs::remove_dir_all(folder)
}

#[cfg(test)]
#[path = "guarded_delete_tests.rs"]
mod tests;
