//! A checkout, a build queue and a runtime folder of a test's own, and `builds` calls in it.

#![allow(dead_code, reason = "each test program uses a part")]

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const WRITER_ENV: &str = "CLAUDE_KIT_BUILD_WRITER";
const WRITER: &str = "s1|a1";

pub struct Checkout(pub PathBuf);

pub struct Said {
    pub out: String,
    pub err: String,
    pub code: Option<i32>,
}

impl Checkout {
    pub fn new(name: &str) -> Checkout {
        let root = std::env::temp_dir().join(format!("kit runs {name} {}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).expect("folder");
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&root).status().expect("git").success());
        Checkout(root)
    }

    pub fn builds_as(&self, writer: &str, args: &[&str]) -> Said {
        let mut command = Command::new(PROGRAM);
        command.arg("builds").args(args).current_dir(self.0.join("sub"));
        for (name, folder) in [("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_RUNTIME", "runtime"), ("CLAUDE_KIT_CACHE_DIR", "cache"), ("CLAUDE_HOME", "claude")] {
            command.env(name, self.0.join(folder));
        }
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_SESSION_ID").env_remove("CARGO_LOG").env(WRITER_ENV, writer);
        let Output { stdout, stderr, status } = command.output().expect("started");
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Said { out: text(&stdout), err: text(&stderr), code: status.code() }
    }

    pub fn builds(&self, args: &[&str]) -> Said {
        self.builds_as(WRITER, args)
    }

    /// The records of all runs, the last started one last.
    pub fn records(&self) -> Vec<Value> {
        let folder = std::fs::read_dir(self.0.join("target/broker/runs")).expect("runs");
        let files = folder.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "json"));
        let mut records: Vec<Value> = files.map(|file| serde_json::from_slice(&std::fs::read(file).expect("read")).expect("a record")).collect();
        records.sort_by_key(|record| record["startedAt"].as_str().map(str::to_string));
        records
    }

    /// The record of the only run.
    pub fn record(&self) -> Value {
        let records = self.records();
        let [record] = &records[..] else { panic!("one record expected: {records:?}") };
        record.clone()
    }

    pub fn output(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join("sub").join(file)).unwrap_or_default()
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
