//! A folder of a test's own, gone with it.

use std::sync::atomic::{AtomicU32, Ordering};

pub struct Folder(pub String);

impl Folder {
    pub fn new(name: &str) -> Folder {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("kit-builds-{name}-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).expect("a folder");
        Folder(dir.to_string_lossy().into_owned())
    }
}

/// Makes `at` lead to the folder `to`: a junction on Windows, which needs no right that a symbolic link does.
pub fn link(at: &std::path::Path, to: &std::path::Path) {
    #[cfg(windows)]
    {
        let native = |path: &std::path::Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &native(at), &native(to)]).output().expect("cmd");
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a link");
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
