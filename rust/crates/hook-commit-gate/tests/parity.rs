//! The port against hooks/commit-gate.mjs, over the commits it refuses and the ones it lets through.

use hook_commit_gate::CHECK;
use hook_core::testing::TempDir;
use hook_parity::{Pair, Side};
use kit_store::cache::testing::hydrated;
use serde_json::{json, Value};

type Files = &'static [(&'static str, &'static str)];

const WHO: [&str; 6] = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
const CODE: Files = &[("src/a.mjs", "export const a = 2;\n")];
const DIRECTIVE: Files = &[(".ai/decisions/KIT-D001-x.md", "---\nid: KIT-D001\ndirective: true\n---\nA rule.\n")];
const CLOSED: Files = &[(".ai/tickets/KIT-T001-x.md", "---\nid: KIT-T001\nstatus: review\n---\nDone.\n")];
const EVIDENCED: Files = &[(".ai/tickets/KIT-T001-x.md", "---\nid: KIT-T001\nstatus: review\n---\n12 passed.\n")];
const MISNAMED: Files = &[(".ai/tickets/KIT-T002-x.md", "---\nid: KIT-T003\nstatus: todo\n---\n")];
const TWICE: Files = &[
    (".ai/tickets/KIT-T004-x.md", "---\nid: KIT-T004\nstatus: todo\n---\n"),
    (".ai/tickets/KIT-T004-y.md", "---\nid: KIT-T004\nstatus: todo\n---\n"),
];
const SPANNING: Files = &[("projects/a/x.md", "x\n"), ("projects/b/y.md", "y\n")];
const UNCOVERED: Files =
    &[("Cargo.toml", "[package]\nname = \"c\"\n"), ("test-map.json", "{}\n"), ("src/lib.rs", "pub fn f() {}\n")];
const EMBEDDED: Files = &[
    ("Cargo.toml", "[package]\nname = \"c\"\n"),
    ("src/lib.rs", "const S: &str = include_str!(\"../data.txt\");\n"),
    ("data.txt", "x\n"),
];
const UNDOCUMENTED: Files = &[("docs/TREE.md", "x\n"), ("src/b.mjs", "export const b = 1;\n")];
const PIN: &str = "160000,1111111111111111111111111111111111111111,sub";

fn git(side: &Side, args: &[&str]) {
    side.git(&[&WHO[..], args].concat());
}

/// An adopted repo with one commit and `files` staged.
fn staged(files: Files) -> impl Fn(&Side) {
    move |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/src/a.mjs", "export const a = 1;\n");
        git(side, &["add", "-A"]);
        git(side, &["commit", "-q", "-m", "start"]);
        for (file, text) in files {
            side.write(&format!("repo/{file}"), text);
            git(side, &["add", "--", file]);
        }
    }
}

/// The staged-provenance rows of a state folder, without their times.
fn rows(state: &TempDir) -> Vec<Value> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(state.path("")).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().ends_with(".staged-provenance.jsonl") {
            for line in std::fs::read_to_string(entry.path()).expect("a log").lines() {
                let mut row: Value = serde_json::from_str(line).expect("a row");
                row.as_object_mut().expect("an object").remove("ts");
                found.push(row);
            }
        }
    }
    found
}

/// Both ways answer `command` alike with exit status `status`; the number of provenance rows logged.
fn judged_alike(pair: &mut Pair, command: &str, status: i32) -> usize {
    // Turn-state file names hold each side's own repo path, so the logs are kept apart and compared by their rows.
    let states = [TempDir::new("state-js"), TempDir::new("state-rs")];
    for (side, state) in pair.sides.iter_mut().zip(&states) {
        side.env.set("CLAUDE_KIT_TURN_STATE", &state.path(""));
    }
    // The port reads store items from the database, which the hydrate fills from the files.
    let db = hydrated(&pair.sides[1].repo);
    pair.sides[1].env.set("CLAUDE_KIT_DB", db.get("CLAUDE_KIT_DB").expect("a database"));
    // Each keeps its own findings: the port what a source embeds, the hook the ids it read from the store's files.
    let caches = [TempDir::new("cache-js"), TempDir::new("cache-rs")];
    for (side, cache) in pair.sides.iter_mut().zip(&caches) {
        side.env.set("CLAUDE_KIT_CACHE_DIR", &cache.path(""));
    }
    let report = pair.compare(CHECK, |side| {
        json!({
            "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": "Bash",
            "tool_input": { "command": command },
        })
    });
    assert_eq!(report.javascript.status, status, "{command}: {}", report.javascript.stderr);
    report.assert_passes();
    assert_eq!(rows(&states[0]), rows(&states[1]), "{command}");
    rows(&states[1]).len()
}

#[test]
fn the_commit_and_store_rules_answer_as_the_hook_does() {
    let cases: [(Files, &str, i32); 12] = [
        (CODE, "git status", 0),
        (CODE, "git commit -m \"x\"", 2),
        (CODE, "git commit -m \"x KIT-T1\"", 0),
        (CODE, "git commit -m \"x [no-log: chore]\"", 0),
        (CODE, "git commit -m \"x ZZZ-T1\"", 2),
        (CODE, "git commit -am \"x\"", 2),
        (CODE, "git add -- src/a.mjs && git commit -m \"x\" -- src/a.mjs", 2),
        (DIRECTIVE, "git commit -m \"x KIT-T1\"", 2),
        (CLOSED, "git commit -m \"x KIT-T1\"", 2),
        (EVIDENCED, "git commit -m \"x KIT-T1\"", 0),
        (MISNAMED, "git commit -m \"x KIT-T1\"", 2),
        (TWICE, "git commit -m \"x KIT-T1\"", 2),
    ];
    let logged: usize = cases.iter().map(|(files, command, status)| judged_alike(&mut Pair::new(staged(files)), command, *status)).sum();
    assert!(logged > 0, "a passing code commit is logged");
}

#[test]
fn the_repo_rules_answer_as_the_hook_does() {
    let cases: [(Files, &str, i32); 6] = [
        (SPANNING, "git commit -m \"x KIT-T1\"", 2),
        (UNCOVERED, "git commit -m \"x KIT-T1\"", 2),
        (UNCOVERED, "git commit -m \"x KIT-T1 [no-test: stub]\"", 0),
        (EMBEDDED, "git commit -m \"x KIT-T1\"", 2),
        (UNDOCUMENTED, "git commit -m \"x KIT-T1\"", 2),
        (CODE, "git add -A", 0),
    ];
    for (files, command, status) in cases {
        judged_alike(&mut Pair::new(staged(files)), command, status);
    }
}

#[test]
fn a_moved_submodule_pointer_is_named_as_the_hook_names_it() {
    let mut pair = Pair::new(staged(&[]));
    for side in &pair.sides {
        git(side, &["update-index", "--add", "--cacheinfo", PIN]);
    }
    judged_alike(&mut pair, "git commit -m \"x KIT-T1\"", 2);
    judged_alike(&mut pair, "git commit -m \"Pin sub to 1111111 KIT-T1\"", 0);
}
