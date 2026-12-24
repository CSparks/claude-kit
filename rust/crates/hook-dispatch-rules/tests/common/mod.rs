//! What the tests share: the node runner and a fixture checkout that is removed when dropped.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

pub const CORPUS: &str = include_str!("../corpus.json");

pub fn kit_root() -> String {
    format!("{}/../../..", env!("CARGO_MANIFEST_DIR")).replace('\\', "/")
}

pub fn node(script: &str, request: &str) -> Value {
    node_with(script, request, &[])
}

/// `node` with `vars` added to the child's environment.
pub fn node_with(script: &str, request: &str, vars: &[(&str, &str)]) -> Value {
    let script = format!("{}/tests/{script}", env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .args([script, format!("{}/hooks", kit_root())])
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node starts");
    child.stdin.take().expect("a pipe").write_all(request.as_bytes()).expect("the request is written");
    let out = child.wait_with_output().expect("node ends");
    assert!(out.status.success(), "node failed");
    serde_json::from_slice(&out.stdout).expect("node prints JSON")
}

pub fn strings(list: &Value) -> Vec<String> {
    list.as_array().expect("a list").iter().map(|v| v.as_str().expect("a string").to_string()).collect()
}

pub struct Checkout {
    /// Forward slashes.
    pub root: String,
}

impl Checkout {
    pub fn write(&self, rel: &str, text: &str) {
        let path = std::path::Path::new(&self.root).join(rel);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        fs::write(path, text).expect("the file is written");
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn ticket(id: &str, kind: &str, title: &str) -> String {
    format!("---\nid: {id}\ntype: {kind}\ntitle: {title}\nstatus: todo\n---\n\n## Description\n{title}\n")
}

/// A game on rapid-game with a feature ticket, a bug ticket, a ruling resting in the inbox and a long-running transcript.
pub fn fixture(name: &str) -> Checkout {
    let dir = std::env::temp_dir().join(format!("kit-dispatch-rules-{name}-{}", std::process::id()));
    let checkout = Checkout { root: dir.to_string_lossy().replace('\\', "/") };
    checkout.write(".ai/config.yml", "project:\n  key: KIT\n");
    checkout.write(".ai/tickets/KIT-T9001-second-track.md", &ticket("KIT-T9001", "feature", "Add another kind of track"));
    checkout.write(".ai/tickets/KIT-T9002-lap-counter.md", &ticket("KIT-T9002", "bug", "The lap counter skips"));
    checkout.write(".ai/inbox/2026-01-02-0900-note.md", "**Maintainer:** \"keep the track editor small and plain\"\n");
    checkout.write("Cargo.toml", "[workspace]\n[workspace.dependencies]\nrg-meshkit = { path = \"rapid-game/rust/rg-meshkit\" }\n");
    checkout.write("rapid-game/rust/rg-meshkit/Cargo.toml", "[package]\nname = \"rg-meshkit\"\n");
    checkout.write("rapid-game/docs/CRATES.md", "| crate | purpose |\n|---|---|\n| rg-meshkit | meshes |\n");
    checkout.write("rapid-game/docs/LESSONS.md", "## L-R01 meshes\nOne mesh per asset.\n");
    checkout.write("transcript.jsonl", "{\"timestamp\":\"2027-01-01T00:00:00Z\"}\n");
    checkout
}
