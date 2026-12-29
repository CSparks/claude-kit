//! The edit's answer asks the crate check's record: the first edit of a shared crate since a passing check, and a
//! `mod` line linking a file nothing shows compiled (KIT-T2557, KIT-T2558).

use std::fs;
use std::time::{Instant, UNIX_EPOCH};

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_file_rules::crate_checks::{record_check, record_private, record_sent, CheckRecord};
use kit_base::{paths, Env};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

const WRITER: &str = "S1|agentA";

struct Repo(TempDir);

impl Repo {
    fn new() -> Repo {
        let dir = TempDir::new("unchecked");
        dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
        for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
            fs::create_dir_all(dir.path(folder)).unwrap();
        }
        dir.write("repo/crates/a/Cargo.toml", "[package]\nname = \"game\"\n");
        dir.write("repo/crates/a/src/lib.rs", "mod a;\n");
        dir.write("repo/crates/a/src/a.rs", "pub fn a() {}\n");
        Repo(dir)
    }

    /// A passing private check by the writer, `after_ms` past the last change of `file`.
    fn checked(&self, file: &str, after_ms: i64) {
        let changed = fs::metadata(self.0.path(file)).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
        let command = "cargo rustc -p game --lib --profile check -- --cfg wip_a";
        let at = i64::try_from(changed.as_millis()).unwrap() + after_ms;
        record_private(&self.turns(), &self.root(), WRITER, command, at, &Env::default());
    }

    fn turns(&self) -> TurnStore {
        TurnStore { dir: self.0.path("state"), uid: None, dry_run: false }
    }

    fn root(&self) -> String {
        paths::git_root(&self.0.path("repo"), &Env::default())
    }

    /// A passing check of `folder` by the writer in the check record.
    fn record(&self, ts: i64, folder: &str) {
        let check = CheckRecord { writer: WRITER.into(), ts, ok: true, scope: vec![self.0.path(folder)], ..CheckRecord::default() };
        record_check(&self.turns(), &self.root(), &check, &Env::default());
    }

    /// The answer to an edit that left `file` holding `after`.
    fn edit(&self, file: &str, old: &str, new: &str, after: &str) -> String {
        self.0.write(file, after);
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "session_id": "S1", "agent_id": "agentA",
            "tool_input": { "file_path": self.0.path(file), "old_string": old, "new_string": new } });
        let call = TestCall::new(payload)
            .cwd(&self.0.path("repo"))
            .env("CLAUDE_KIT_BUILD_SLOT_DIR", &self.0.path("slots"))
            .env("CLAUDE_KIT_TURN_STATE", &self.0.path("state"))
            .build();
        CHECK.run(&call).unwrap().context.unwrap_or_default()
    }

    fn link(&self, old: &str, new: &str) -> String {
        self.edit("repo/crates/a/src/lib.rs", old, new, &format!("mod a;\n{new}\n"))
    }
}

const WIP: &str = "#[cfg(wip_a)]\nmod b;";

#[test]
fn a_file_linked_after_its_private_check_is_silent() {
    let repo = Repo::new();
    repo.0.write("repo/crates/a/src/b.rs", "pub fn b() {}\n");
    repo.checked("repo/crates/a/src/b.rs", 1);
    repo.edit("repo/crates/a/src/a.rs", "a", "a", "pub fn a() {}\n");
    assert_eq!(repo.link(WIP, "mod b;"), "");
}

#[test]
fn a_file_linked_unchecked_names_the_command_that_checks_it_alone() {
    let repo = Repo::new();
    repo.0.write("repo/crates/a/src/b.rs", "pub fn b() {}\n");
    // A passing check while nothing linked the file never compiled it.
    repo.record(i64::MAX, "repo/crates/a");
    let said = repo.link("", "pub mod b;");
    assert!(said.contains("`mod b;`") && said.contains("cargo rustc -p game --lib --profile check -- --cfg wip_"), "{said}");
    // Nor did one older than the file's last change.
    let stale = Repo::new();
    stale.0.write("repo/crates/a/src/b.rs", "pub fn b() {}\n");
    stale.checked("repo/crates/a/src/b.rs", -5000);
    assert!(stale.link(WIP, "mod b;").contains("`mod b;`"));
}

#[test]
fn a_file_written_in_the_same_batch_is_named() {
    let repo = Repo::new();
    repo.checked("repo/crates/a/src/a.rs", 1);
    repo.record(i64::MAX, "repo/crates/a");
    repo.0.write("repo/crates/a/src/b/mod.rs", "pub fn b() {}\n");
    assert!(repo.link("", "mod b;").contains("`mod b;`"));
    assert!(repo.link("", "mod c;").contains("`mod c;`"), "its file is not written yet");
}

#[test]
fn a_cfg_in_front_of_the_line_or_a_line_already_there_is_no_link() {
    let repo = Repo::new();
    repo.edit("repo/crates/a/src/a.rs", "a", "a", "pub fn a() {}\n");
    assert_eq!(repo.link("", "#[cfg(test)]\nmod b;"), "");
    assert_eq!(repo.link("", "#[cfg(wip_a)] mod b;"), "");
    // The cfg stands above the lines the edit sent.
    assert_eq!(repo.edit("repo/crates/a/src/lib.rs", "", "mod b;", "mod a;\n#[cfg(test)]\nmod b;\n"), "");
    assert_eq!(repo.link("mod b;\nfn x() {}", "mod b;\nfn y() {}"), "");
}

/// The answer to a call whose result carries the whole earlier file.
fn answered(repo: &Repo, tool: &str, input: Value, response: Value) -> String {
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": tool, "session_id": "S1", "agent_id": "agentA",
        "tool_input": input, "tool_response": response });
    let call = TestCall::new(payload)
        .cwd(&repo.0.path("repo"))
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &repo.0.path("slots"))
        .env("CLAUDE_KIT_TURN_STATE", &repo.0.path("state"))
        .build();
    let said = CHECK.run(&call).unwrap().context.unwrap_or_default();
    assert_eq!(call.env.starts() + call.env.shared_starts(), 0, "no program is started");
    said
}

#[test]
fn an_edit_that_drops_only_the_cfg_line_links_the_file() {
    let repo = Repo::new();
    let lib = repo.0.path("repo/crates/a/src/lib.rs");
    repo.0.write("repo/crates/a/src/b.rs", "pub fn b() {}\n");
    repo.0.write("repo/crates/a/src/lib.rs", "mod a;\nmod b;\n");
    let dropped = || {
        let input = json!({ "file_path": lib, "old_string": "#[cfg(wip_a)]\n", "new_string": "" });
        answered(&repo, "Edit", input, json!({ "originalFile": format!("mod a;\n{WIP}\n") }))
    };
    assert!(dropped().contains("`mod b;`"), "no private check passed");
    repo.checked("repo/crates/a/src/b.rs", 1);
    assert!(!dropped().contains("`mod b;`"));
}

#[test]
fn a_rewritten_file_names_only_what_it_newly_links() {
    let repo = Repo::new();
    let lib = repo.0.path("repo/crates/a/src/lib.rs");
    repo.0.write("repo/crates/a/src/lib.rs", "mod a;\nmod b;\n");
    let said = answered(&repo, "Write", json!({ "file_path": lib, "content": "mod a;\nmod b;\n" }), json!({ "type": "update", "originalFile": "mod a;\n" }));
    assert!(said.contains("`mod b;`") && !said.contains("`mod a;`"), "{said}");
}

#[test]
fn a_crate_is_named_at_the_first_edit_since_its_passing_check() {
    let repo = Repo::new();
    let widen = || repo.edit("repo/crates/a/src/a.rs", "fn a() {}", "pub(crate) fn a() {}", "pub(crate) fn a() {}\n");
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "session_id": "S1", "agent_id": "agentA",
        "tool_input": { "file_path": repo.0.path("repo/crates/a/src/new.rs"), "content": "fn n() {}" },
        "tool_response": { "type": "create", "filePath": repo.0.path("repo/crates/a/src/new.rs") } });
    let created = TestCall::new(payload).cwd(&repo.0.path("repo")).env("CLAUDE_KIT_TURN_STATE", &repo.0.path("state")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &repo.0.path("slots")).build();
    let new_file = CHECK.run(&created).unwrap().context.unwrap_or_default();
    assert!(!new_file.contains("every writer's build of"), "an unlinked file is in no build: {new_file}");
    let said = widen();
    assert!(said.contains("cargo check -p game --lib") && said.contains("game"), "{said}");
    assert_eq!(widen(), "", "once until a check passes");
    repo.record(10, "repo/crates/a");
    assert!(widen().contains("cargo check -p game --lib"), "a passing check re-arms it");
    assert_eq!(widen(), "");
    repo.record(20, "repo/crates/other");
    assert_eq!(widen(), "", "a check of another crate does not");
}

/// An edit that lands after a detached check went out is not covered by it, and no record of it exists yet (KIT-T2561).
#[test]
fn an_edit_after_a_sent_check_is_named_again() {
    let repo = Repo::new();
    let edit = || repo.edit("repo/crates/a/src/a.rs", "a", "a", "pub fn a() {}\n");
    assert!(!edit().is_empty());
    assert_eq!(edit(), "");
    let sent = "builds --run \"cargo check -p game --lib\" --out target/t.txt 2>&1 | tail -8";
    record_sent(&repo.turns(), &repo.root(), WRITER, sent, 10, &Env::default());
    assert!(edit().contains("cargo check -p game --lib"));
    record_sent(&repo.turns(), &repo.root(), WRITER, "builds --ended 4", 20, &Env::default());
    assert_eq!(edit(), "", "a command that compiles nothing");
}

#[test]
fn a_linking_edit_answers_inside_the_hook_limit() {
    let repo = Repo::new();
    for at in 0..500 {
        repo.record(at, "repo/crates/a");
    }
    repo.0.write("repo/crates/a/src/b.rs", "pub fn b() {}\n");
    let started = Instant::now();
    assert!(!repo.link("", "mod b;").is_empty());
    let linking = started.elapsed();
    let started = Instant::now();
    repo.edit("repo/crates/a/src/a.rs", "a", "a", "pub fn a() {}\n");
    let plain = started.elapsed();
    println!("linking edit {linking:?}, plain edit {plain:?}");
    if !cfg!(debug_assertions) {
        assert!(linking.as_millis() < 100 && plain.as_millis() < 100, "{linking:?} {plain:?}");
    }
}
