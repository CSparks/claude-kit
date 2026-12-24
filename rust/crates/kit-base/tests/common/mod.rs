//! Throwaway folders, git and node for the tests.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Scratch {
        let name = format!("kit-base-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Scratch(dir)
    }

    /// The folder's real path, as `realpathSync.native` gives it.
    pub fn path(&self) -> String {
        kit_base::jspath::realpath(self.0.to_str().expect("unicode path")).expect("real path")
    }

    pub fn at(&self, relative: &str) -> String {
        kit_base::jspath::join(kit_base::jspath::Style::native(), &[&self.path(), relative])
    }

    pub fn write(&self, relative: &str, text: &str) -> String {
        let file = self.at(relative);
        std::fs::create_dir_all(std::path::Path::new(&file).parent().expect("parent")).expect("folder");
        std::fs::write(&file, text).expect("write");
        file
    }

    pub fn folder(&self, relative: &str) -> String {
        let dir = self.at(relative);
        std::fs::create_dir_all(&dir).expect("folder");
        dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Git's trimmed output, "" when it failed.
pub fn git(cwd: &str, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(cwd).output().expect("git");
    if output.status.success() { String::from_utf8_lossy(&output.stdout).trim().to_string() } else { String::new() }
}

pub fn init_repo(dir: &str) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "t@t"]);
    git(dir, &["config", "user.name", "t"]);
}

pub fn kit_root() -> String {
    format!("{}/../../..", env!("CARGO_MANIFEST_DIR"))
}

/// What an ES module run in the kit's root prints, as JSON. `input` is `process.argv[1]` parsed.
pub fn node(script: &str, input: &Value) -> Value {
    let program = format!("const input = JSON.parse(process.argv[1]);\n{script}");
    let output = Command::new("node")
        .args(["--input-type=module", "-e", &program, &input.to_string()])
        .current_dir(kit_root())
        .output()
        .expect("node");
    assert!(output.status.success(), "node: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("node printed JSON")
}
