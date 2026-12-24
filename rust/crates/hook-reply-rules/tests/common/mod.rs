//! A throwaway folder and the one node process a comparison runs.

use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

/// Runs `tests/oracle/<script>` and reads the JSON it prints.
pub fn oracle(script: &str, args: &[&str], env: &[(&str, &str)]) -> Value {
    let path = format!("{}/tests/oracle/{script}", env!("CARGO_MANIFEST_DIR"));
    let output = Command::new("node").arg(path).args(args).envs(env.iter().copied()).output().expect("node runs");
    assert!(output.status.success(), "{script}: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("the oracle prints JSON")
}

/// Fails naming every key of `theirs` that `mine` answers differently.
#[allow(dead_code)]
pub fn same(mine: &Value, theirs: &Value) {
    let differing: Vec<String> = theirs
        .as_object()
        .expect("an object of answers")
        .iter()
        .filter(|(key, value)| &mine[key.as_str()] != *value)
        .map(|(key, value)| format!("== {key}\n  js:   {value}\n  rust: {}", mine[key.as_str()]))
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// A folder of its own, removed when dropped.
#[allow(dead_code)]
pub struct Temp(pub String);

#[allow(dead_code)]
impl Temp {
    pub fn new() -> Temp {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("kit-reply-rules-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).expect("a temp folder");
        Temp(path.to_string_lossy().into_owned())
    }

    pub fn path(&self, relative: &str) -> String {
        std::path::Path::new(&self.0).join(relative).to_string_lossy().into_owned()
    }

    pub fn write(&self, relative: &str, text: &str) -> String {
        let path = self.path(relative);
        if let Some(parent) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(parent).expect("a parent folder");
        }
        std::fs::write(&path, text).expect("a fixture file");
        path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
