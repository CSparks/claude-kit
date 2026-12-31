//! The hook's cases of hooks/broken-crates.test.mjs, its guards, and the same payloads through the JavaScript.

use std::fs;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{Answer, Call, Check};
use hook_parity::Pair;
use kit_base::iso_time::iso_string;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

const BREAKER: &str = "S1|agentBreaker";

/// A marker for `crate_dir` in the slot folder `slots`, under the file name the marker store gives it.
fn mark(slots: &str, crate_dir: &str, writer: &str, at_ms: i64) -> String {
    let digest = Sha1::digest(crate_dir.replace('\\', "/").to_lowercase().as_bytes());
    let name: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let file = format!("{slots}/broken-crates/{name}.json");
    let marker = json!({ "crate": crate_dir, "tree": crate_dir, "error": "error[E0425]: cannot find value `x`", "writer": writer,
        "label": "cargo check -p a", "since": iso_string(at_ms), "checkedAt": iso_string(at_ms), "checker": "S1|agentVictim", "told": [] });
    fs::create_dir_all(format!("{slots}/broken-crates")).unwrap();
    fs::write(&file, format!("{marker}\n")).unwrap();
    file
}

struct Tree {
    dir: TempDir,
    marker: String,
}

#[test]
fn each_writer_a_break_may_be_from_is_told_once() {
    let tree = tree(true);
    let mut marker: Value = serde_json::from_str(&fs::read_to_string(&tree.marker).unwrap()).unwrap();
    marker["writer"] = json!("");
    marker["candidates"] = json!(["S1|agentOne", "S1|agentTwo"]);
    fs::write(&tree.marker, format!("{marker}\n")).unwrap();
    for agent in ["agentOne", "agentTwo"] {
        let told = tree.run("S1", agent).refusal.unwrap_or_default();
        assert!(told.contains("cannot be told"), "{agent}: {told}");
        assert!(tree.run("S1", agent).refusal.is_none(), "{agent} is told once");
    }
    assert!(tree.run("S1", "agentThree").refusal.is_none());
}

#[test]
fn a_writer_of_the_crate_who_did_not_edit_the_failing_file_hears_one_line() {
    let tree = tree(true);
    let mut marker: Value = serde_json::from_str(&fs::read_to_string(&tree.marker).unwrap()).unwrap();
    marker["writer"] = json!("");
    marker["candidates"] = json!(["S1|agentOne", "S1|agentTwo"]);
    marker["editors"] = json!(["S1|agentTwo"]);
    fs::write(&tree.marker, format!("{marker}\n")).unwrap();
    let other = tree.run("S1", "agentOne");
    let line = other.context.unwrap_or_default();
    assert!(other.refusal.is_none() && line.lines().count() == 1 && line.contains("S1|agentTwo, not by you"), "{line}");
    assert!(tree.run("S1", "agentOne").context.is_none(), "once");
    let editor = tree.run("S1", "agentTwo").refusal.unwrap_or_default();
    assert!(editor.contains("Fix it before any other work"), "{editor}");
}

fn tree(adopted: bool) -> Tree {
    let dir = TempDir::new("notice");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/crates/a/src", "slots"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    if adopted {
        fs::create_dir_all(dir.path("repo/.ai")).unwrap();
    }
    let marker = mark(&dir.path("slots"), &dir.path("repo/crates/a"), BREAKER, TEST_NOW_MS - 60_000);
    Tree { dir, marker }
}

impl Tree {
    fn call(&self, session: &str, agent: &str) -> Call {
        TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": session, "agent_id": agent }))
            .cwd(&self.dir.path("repo"))
            .env("CLAUDE_KIT_BUILD_SLOT_DIR", &self.dir.path("slots"))
            .build()
    }

    fn run(&self, session: &str, agent: &str) -> Answer {
        CHECK.run(&self.call(session, agent)).unwrap()
    }

    fn told(&self) -> Value {
        serde_json::from_str::<Value>(&fs::read_to_string(&self.marker).unwrap()).unwrap()["told"].clone()
    }
}

#[test]
fn the_breaking_writer_is_told_once() {
    let tree = tree(true);
    assert!(!tree.run("S1", "agentVictim").is_refusal(), "another writer is not told");
    assert!(!tree.run("", "agentBreaker").is_refusal(), "a call with no session is nobody's");
    let said = tree.run("S1", "agentBreaker").refusal.expect("told");
    for part in ["crates/a", "E0425", "Fix it before any other work", "To exclude from this check (id: crate-check)"] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(said.starts_with('\n'), "{said}");
    assert_eq!(tree.told(), json!([BREAKER]));
    assert!(!tree.run("S1", "agentBreaker").is_refusal(), "once per marker");
}

#[test]
fn a_refused_or_dropped_edit_is_named_and_a_later_one_is_told_again() {
    let tree = tree(true);
    let at = iso_string(TEST_NOW_MS - 30_000);
    let file = tree.dir.path("repo/crates/a/src/user.rs");
    let row = |content: Value, at: &str| format!("{}\n", json!({ "timestamp": at, "message": { "content": [content] } }));
    let edit = |id: &str, file: &str| row(json!({ "type": "tool_use", "id": id, "name": "Edit", "input": { "file_path": file } }), &at);
    let ended = |id: &str, said: &str, at: &str| row(json!({ "type": "tool_result", "tool_use_id": id, "is_error": true, "content": said }), at);
    let mut rows = edit("t1", &file) + &ended("t1", "This call has not run, because a message for you came first.", &at);
    tree.dir.write("session/subagents/agent-agentBreaker.jsonl", &rows);
    let run = || {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": "S1", "agent_id": "agentBreaker", "transcript_path": tree.dir.path("session.jsonl") });
        let call = TestCall::new(payload).cwd(&tree.dir.path("repo")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &tree.dir.path("slots")).build();
        CHECK.run(&call).unwrap().refusal.unwrap_or_default()
    };
    let said = run();
    assert!(said.contains("did not land") && said.contains("src/user.rs") && said.contains("then drop the old one"), "{said}");
    assert_eq!(run(), "", "once for the same refusals");
    let later = iso_string(TEST_NOW_MS - 5_000);
    rows += &(edit("t2", &tree.dir.path("repo/crates/a/src/other.rs")) + &ended("t2", "BLOCKED: a cargo build still compiles it", &later));
    tree.dir.write("session/subagents/agent-agentBreaker.jsonl", &rows);
    let again = run();
    assert!(again.contains("src/user.rs, src/other.rs"), "{again}");
    rows += &(edit("t3", &file) + &edit("t4", &tree.dir.path("repo/crates/a/src/other.rs")));
    tree.dir.write("session/subagents/agent-agentBreaker.jsonl", &rows);
    assert_eq!(run(), "", "both are sent again");
}

#[test]
fn a_new_module_file_brings_the_private_check_once() {
    let dir = TempDir::new("unlinked");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("repo/crates/a/Cargo.toml", "[package]\nname = \"game\"\nversion = \"0.1.0\"\n");
    dir.write("repo/crates/a/src/lib.rs", "pub fn f() {}\n");
    let created = |file: &str, kind: &str| {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "session_id": "S1", "agent_id": "agentBreaker",
            "transcript_path": dir.path("session.jsonl"), "tool_response": { "type": kind, "filePath": dir.path(file) } });
        let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &dir.path("slots")).build();
        CHECK.run(&call).unwrap().context.unwrap_or_default()
    };
    let said = created("repo/crates/a/src/boss/mod.rs", "create");
    assert!(said.contains("mod boss;") && said.contains("cargo rustc -p game --lib --profile check -- --cfg wip_"), "{said}");
    for (file, kind) in [("repo/crates/a/src/lib.rs", "create"), ("repo/crates/a/src/a.rs", "update"), ("repo/crates/a/tests/a.rs", "create")] {
        assert_eq!(created(file, kind), "", "{file} {kind}");
    }
    dir.write("session/subagents/agent-agentBreaker.jsonl", &format!("{}\n", json!({ "attachment": said })));
    assert_eq!(created("repo/crates/a/src/other.rs", "create"), "", "once a writer");
}

#[test]
fn a_changed_signature_still_called_elsewhere_names_its_callers() {
    let dir = TempDir::new("signature");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("repo/crates/a/src/lib.rs", "mod floor;\nfn go() { floor::laid(1); }\n");
    dir.write("repo/crates/a/src/floor.rs", "pub fn laid(a: u32) {}\nfn here() { laid(1); }\n");
    dir.write("repo/crates/a/tests/other.rs", "fn relaid(a: u32) {}\nfn t() { relaid(1); }\n");
    let edited = |old: &str, new: &str| {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "session_id": "S1",
            "tool_input": { "file_path": dir.path("repo/crates/a/src/floor.rs"), "old_string": old, "new_string": new } });
        let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &dir.path("slots")).build();
        CHECK.run(&call).unwrap().context.unwrap_or_default()
    };
    let said = edited("pub fn laid(a: u32) {", "pub fn laid(a: u32, b: u32) {");
    assert!(said.contains("`laid`") && said.contains("src/lib.rs.") && said.contains("in this batch"), "{said}");
    assert_eq!(edited("pub fn laid(a: u32) {", "pub fn laid(\n    a: u32,\n) {"), "", "layout alone");
    assert_eq!(edited("pub fn laid(a: u32) {\n    1", "pub fn laid(a: u32) {\n    2"), "", "body alone");
    assert_eq!(edited("fn here(a: u32) {", "fn here() {"), "", "a private function");
}

#[test]
fn a_new_file_deriving_an_engine_type_without_the_import_is_given_the_line() {
    let dir = TempDir::new("derives");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("repo/game/Cargo.toml", "[package]\nname = \"game\"\n[dependencies]\nrg-engine.workspace = true\n");
    dir.write("repo/plain/Cargo.toml", "[package]\nname = \"plain\"\n");
    let created = |file: &str, content: &str| {
        dir.write(file, content);
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "session_id": "S1",
            "tool_input": { "content": content }, "tool_response": { "type": "create", "filePath": dir.path(file) } });
        let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &dir.path("slots")).build();
        CHECK.run(&call).unwrap().context.unwrap_or_default()
    };
    let bare = "#[derive(Clone, Component)]\nstruct Chest;\n";
    assert!(created("repo/game/tests/chest.rs", bare).contains("use rg_engine::derive_paths::*;"));
    for (file, content) in [("repo/game/tests/a.rs", "use rg_engine::derive_paths::*;\n#[derive(Component)]\nstruct A;\n"),
        ("repo/game/tests/b.rs", "#[derive(Clone, Debug)]\nstruct B;\n"), ("repo/plain/tests/c.rs", bare)] {
        assert_eq!(created(file, content), "", "{file}");
    }
}

#[test]
fn an_unadopted_or_excluded_repo_keeps_the_notice() {
    let plain = tree(false);
    assert!(!plain.run("S1", "agentBreaker").is_refusal());
    assert_eq!(plain.told(), json!([]));

    let excluded = tree(true);
    excluded.dir.write("repo/.claude-kit-ignore.yaml", "crate-check:\n  - \"**\"\n");
    assert!(!excluded.run("S1", "agentBreaker").is_refusal(), "`**` covers the root itself");
    assert_eq!(excluded.told(), json!([]));
}

#[test]
fn a_call_past_its_limit_leaves_the_marker_untold() {
    let tree = tree(true);
    let mut late = tree.call("S1", "agentBreaker");
    late.deadline = Instant::now();
    assert!(!CHECK.run(&late).unwrap().is_refusal());
    assert_eq!(tree.told(), json!([]));
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap();
    let cases = [
        ("agentBreaker", true, 2),
        ("agentVictim", true, 0),
        ("agentBreaker", false, 0),
    ];
    for (agent, adopted, status) in cases {
        let slots = [TempDir::new("slots-js"), TempDir::new("slots-rs")];
        let mut pair = Pair::new(|side| {
            side.write("repo/crates/a/src/lib.rs", "pub fn f() {}\n");
            if !adopted {
                fs::remove_dir_all(format!("{}/.ai", side.repo)).unwrap();
            }
        });
        let markers: Vec<String> = pair
            .sides
            .iter_mut()
            .zip(&slots)
            .map(|(side, slot)| {
                side.env.set("CLAUDE_KIT_BUILD_SLOT_DIR", &slot.path(""));
                mark(&slot.path(""), &format!("{}/crates/a", side.repo), "parity|agentBreaker", now - 90_000)
            })
            .collect();
        for round in [status, 0] {
            // The launcher runs the web page rider after this hook; a fresh stamp holds it off, so no server starts.
            pair.sides.iter().for_each(|side| side.write("state/rider-web-ui-ensure.mjs.stamp", ""));
            let report = pair.compare(CHECK, |side| {
                json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": "parity", "cwd": side.repo, "agent_id": agent })
            });
            report.assert_passes();
            assert_eq!(report.javascript.status, round, "{agent} {adopted}: {}", report.javascript.stderr);
        }
        let told: Vec<Value> = markers.iter().map(|file| serde_json::from_str::<Value>(&fs::read_to_string(file).unwrap()).unwrap()["told"].clone()).collect();
        assert_eq!(told[0], told[1]);
    }
}
