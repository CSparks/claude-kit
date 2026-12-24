//! A fixture folder for this crate's tests, removed on drop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kit-broker-{name}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Scratch(dir)
    }

    pub fn root(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    pub fn path(&self, rel: &str) -> String {
        rel.split('/').fold(self.0.clone(), |dir, part| dir.join(part)).to_string_lossy().into_owned()
    }

    pub fn write(&self, rel: &str, text: &str) -> String {
        let path = self.path(rel);
        std::fs::create_dir_all(PathBuf::from(&path).parent().expect("parent")).expect("fixture folder");
        std::fs::write(&path, text).expect("fixture file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
