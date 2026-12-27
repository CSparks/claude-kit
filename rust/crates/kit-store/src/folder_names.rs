//! The names in a folder, listed again only when the folder changed. The resident service asks for the same few hundred
//! folders at every event; a folder's modification time moves when an entry is added, removed or renamed in it, never
//! when a file in it is written.

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// A folder changed this lately is listed again: two changes inside one clock step leave one modification time.
const SETTLED: Duration = Duration::from_secs(2);

#[derive(Debug, Default, PartialEq)]
pub struct Names {
    pub folders: Vec<String>,
    pub others: Vec<String>,
}

struct Listed {
    changed: SystemTime,
    names: Arc<Names>,
}

static LISTED: LazyLock<Mutex<HashMap<String, Listed>>> = LazyLock::new(Mutex::default);

fn list(dir: &str) -> Names {
    let mut names = Names::default();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let held = if entry.file_type().is_ok_and(|t| t.is_dir()) { &mut names.folders } else { &mut names.others };
        held.push(name);
    }
    names.folders.sort();
    names
}

/// The names in `dir`, folders sorted; none when it cannot be read.
pub fn names_in(dir: &str) -> Arc<Names> {
    let held = || LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(changed) = fs::metadata(dir).and_then(|meta| meta.modified()) else {
        held().remove(dir);
        return Arc::default();
    };
    if let Some(listed) = held().get(dir).filter(|listed| listed.changed == changed) {
        return listed.names.clone();
    }
    let names = Arc::new(list(dir));
    if changed.elapsed().is_ok_and(|age| age > SETTLED) {
        held().insert(dir.to_string(), Listed { changed, names: names.clone() });
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_listed_again_when_and_only_when_it_changed() {
        let dir = std::env::temp_dir().join(format!("kit-folder-names-{}", std::process::id()));
        let path = dir.to_string_lossy().into_owned();
        fs::create_dir_all(dir.join("inner")).expect("folder");
        fs::write(dir.join("one"), "").expect("file");
        assert_eq!(*names_in(&path), Names { folders: vec!["inner".into()], others: vec!["one".into()] });
        fs::write(dir.join("two"), "").expect("file");
        assert_eq!(names_in(&path).others.len(), 2, "a folder still changing is never answered from the last listing");

        std::thread::sleep(SETTLED + Duration::from_millis(100));
        let settled = names_in(&path);
        fs::write(dir.join("two"), "longer").expect("file");
        assert!(Arc::ptr_eq(&settled, &names_in(&path)), "a file written in it is no change of its names");
        fs::write(dir.join("three"), "").expect("file");
        assert_eq!(names_in(&path).others.len(), 3);

        fs::remove_dir_all(&dir).expect("removed");
        assert_eq!(*names_in(&path), Names::default());
    }
}
