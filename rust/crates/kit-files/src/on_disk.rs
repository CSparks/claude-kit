//! The questions and changes the commands put to the disk. Every path was judged before: it lies below the top of the
//! checkout by its real path, or was refused.

use std::{fs, io};

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_base::whole_write;

fn local(path: &str) -> io::Result<LocalPath> {
    LocalPath::full(path).ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, format!("{path} is no file of a local drive")))
}

/// `path` as seen from the folder `root`, both in full.
pub fn relative(root: &str, path: &str) -> String {
    jspath::relative(Style::native(), root, path)
}

/// True for `root` itself and what lies below it.
pub fn is_inside(root: &str, path: &str) -> bool {
    let rel = relative(root, path);
    !rel.starts_with("..") && !jspath::is_absolute(Style::native(), &rel)
}

pub fn is_link(path: &str) -> bool {
    local(path).and_then(|path| path.symlink_metadata()).is_ok_and(|found| found.is_symlink())
}

/// A link among `path` and the folders between it and the real folder `root`.
pub fn link_on_the_way(path: &str, root: &str) -> Option<String> {
    let mut at = path.to_string();
    loop {
        if is_link(&at) {
            return Some(at);
        }
        let parent = jspath::dirname(Style::native(), &at);
        if parent == at || jspath::realpath(&at).as_deref() == Some(root) {
            return None;
        }
        at = parent;
    }
}

/// Anything but a folder stands at the path, a link that leads nowhere included.
pub fn holds_a_file(path: &str) -> bool {
    local(path).and_then(|path| path.symlink_metadata()).is_ok_and(|found| !found.is_dir())
}

/// A stop on the way leaves the file as it was; the folders above it are made.
pub fn write(path: &str, bytes: &[u8]) -> io::Result<()> {
    let path = local(path)?;
    if !path.stays_local() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{path} leads off the local drives")));
    }
    fs::create_dir_all(jspath::dirname(Style::native(), path.as_str()))?;
    whole_write::write(path.as_str(), bytes)
}

/// A file that is not there is as good as removed.
pub fn remove(path: &str) -> io::Result<()> {
    match fs::remove_file(local(path)?.as_str()) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// Removes a folder that has nothing in it, and leaves any other.
pub fn remove_if_empty(path: &str) {
    if let Ok(path) = local(path) {
        let _ = fs::remove_dir(path.as_str());
    }
}
