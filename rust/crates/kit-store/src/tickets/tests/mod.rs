//! Cases ported from the JavaScript tests, and comparisons with the JavaScript on the same inputs.

mod compare;
mod files;
mod pure;

use std::fs;
use std::path::PathBuf;

/// A fresh fixture folder; `done` removes it.
pub struct Fixture {
    pub path: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Fixture {
        let path = std::env::temp_dir().join(format!("kit-tickets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        // The canonical spelling, so both runtimes name the folder alike.
        let real = kit_base::jspath::realpath(&path.to_string_lossy()).unwrap();
        Fixture { path: PathBuf::from(real) }
    }

    pub fn text(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub fn write(&self, rel: &str, content: &str) -> PathBuf {
        let file = self.path.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, content).unwrap();
        file
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn kit_root() -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    kit_base::jspath::realpath(&root.to_string_lossy()).unwrap()
}
