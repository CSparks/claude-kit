#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::both;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const TOGETHER: usize = 6;

use hook_core::testing::{TempDir, TestCall};
use hook_parity::Side;
use hook_pre_write::CHECK;
use serde_json::{json, Value};

fn payload(side: &Side, tool: &str, file: &str, input: Value) -> Value {
    let mut input = input;
    let path = if file.is_empty() { String::new() } else { format!("{}/{file}", side.repo) };
    input["file_path"] = Value::from(path);
    json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "parity", "cwd": side.repo, "tool_input": input })
}

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "legacy_dir: legacy\nwrite_policy:\n  forbidden:\n    - glob: \"frozen/**\"\n      reason: \"kept as a reference\"\n");
    side.write("repo/.ai/tickets/KIT-T1-a.md", "---\nid: KIT-T1\n---\n\n## Notes\nold\n");
    side.write("repo/src/a.js", "export const A = 1;\n/*\n * block\n */\nconst text = 'x';\n");
    side.write("repo/long.js", &"a();\n".repeat(599));
    side.write("repo/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
}

fn write(file: &str, content: &str) -> (&'static str, String, Value) {
    ("Write", file.to_string(), json!({ "content": content }))
}

fn edit(file: &str, old: &str, new: &str) -> (&'static str, String, Value) {
    ("Edit", file.to_string(), json!({ "old_string": old, "new_string": new }))
}

/// Each case and the status the JavaScript ends it with, so a comparison that never refuses cannot pass.
#[test]
fn the_port_answers_as_the_hook_does() {
    let long_comment = "// line\n".repeat(21);
    let cases = [
        (write("src/b.js", "export function f() { return g(); }\n"), 0),
        (write("src/b.js", "// TODO: later\nexport const A = 1;\n"), 2), // claude-kit-ignore todo-markers
        (write("src/b.js", "// removed the old path\nexport const A = 1;\n"), 2),
        (write("src/b.js", "wait(5000);\n"), 2),
        (write("src/b.js", "const WAIT = 5000; go(2, -1.0, { retries: 7 });\n"), 0),
        (write("src/b.js", "const s = `wait ${n} 5000`; // about 70000\n"), 0),
        (write("src/b.jsx", "return (<p>Over 9000 sold</p>);\n"), 0),
        (write("src/b.js", "db.run('select * from t');\n"), 2),
        (write("src/b.js", "q(`SELECT a FROM t WHERE id = ${id}`);\n"), 0),
        (write("src/b.js", &long_comment), 2),
        (write("src/b.js", "// changed on 2026-01-02\nexport const A = 1;\n"), 2),
        (write("src/b.js", "// the default is => 2026-01-02\nexport const A = 1;\n"), 0),
        (write("src/b.js", "// claude-kit-ignore-file magic-numbers\nwait(5000);\n"), 0),
        (write("src/b.js", &"a();\n".repeat(700)), 2),
        (write("src/b.js", &"a();\n".repeat(400)), 0),
        (edit("src/a.js", "const text = 'x';", "wait(5000);"), 2),
        (edit("src/a.js", " * block", " * waits 5000 ms"), 0),
        (edit("long.js", "a();\n", "a();\nb();\nc();\nd();\n"), 2),
        (write("frozen/x.js", "export const A = 1;\n"), 2),
        (write("legacy/x.js", "wait(5000);\n"), 0),
        (write(".ai/tickets/KIT-T9-new.md", "x\n"), 2),
        (edit(".ai/tickets/KIT-T1-a.md", "old", "new"), 2),
        (write(".ai/SESSION.md", "x\n"), 2),
        (write("notes.md", "[gone](missing.md) [web](https://a.b) [here](src/a.js#L1)\n"), 0),
        (write("x.toml", &"# line\n".repeat(21)), 2),
        (write("x.json", "{\"a\": 5000}\n"), 0),
        (write("x.scss", "a { margin: 12px; }\nb { margin: 12px; }\nc { margin: 12px; }\n"), 2),
        (write("x.scss", "@if $a > 3 { b: c; }\n"), 0),
        (write("x.rs", "const A: u32 = 5000;\nfn f() { g(5000) }\n"), 0),
        (write("crates/new/src/lib.rs", "pub fn f() {}\n"), 2),
        (write("LICENSE", "// TODO\n"), 0), // claude-kit-ignore todo-markers
        (write("node_modules/a/b.js", "wait(5000);\n"), 0),
        (write("", "x"), 0),
    ];
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..TOGETHER {
            scope.spawn(|| {
                while let Some(((tool, file, input), status)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let event = |side: &Side| payload(side, tool, file, input.clone());
                    let compared = both(CHECK, seed, &[&event as &dyn Fn(&Side) -> Value]);
                    let ended = compared.javascript.status;
                    if ended != *status {
                        failed.lock().unwrap().push(format!("{file} {input}: the JavaScript ends {ended} where {status} is meant"));
                    }
                    if let Some(why) = compared.differs {
                        failed.lock().unwrap().push(format!("{file}: {why}"));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "{} failing:\n{}", failed.len(), failed.join("\n\n"));
}

fn repo(temp: &TempDir) -> String {
    let done = std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().expect("git");
    assert!(done.success());
    temp.write("repo/.ai/config.yml", "");
    temp.path("repo")
}

fn call(temp: &TempDir, repo: &str, tool: &str, file: &str, input: Value) -> TestCall {
    let mut input = input;
    input["file_path"] = Value::from(file);
    let mut call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "s", "tool_input": input })).cwd(repo);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    call.env("CLAUDE_KIT_TURN_STATE", &temp.path("state")).env("USERPROFILE", &temp.path("home")).env("HOME", &temp.path("home"))
}

/// A number in a file that is no source code is no magic number: a deliberate difference from the JavaScript, which
/// refused `hooks/OFF` for the date it holds.
#[test]
fn only_source_code_is_judged_for_magic_numbers() {
    let temp = TempDir::new("pre-write-numbers");
    let repo = repo(&temp);
    for name in ["OFF", "notes.log", "a.unknown"] {
        let answer = call(&temp, &repo, "Write", &temp.path(&format!("repo/{name}")), json!({ "content": "off since 2026-12-24\n" })).run(CHECK).unwrap();
        assert!(!answer.is_refusal(), "{name}: {:?}", answer.refusal);
    }
    let answer = call(&temp, &repo, "Write", &temp.path("repo/a.js"), json!({ "content": "wait(2026);\n" })).run(CHECK).unwrap();
    assert!(answer.is_refusal());
}

/// The agent reads a warning about a file once, not with each of its edits, and a new kind of warning again.
#[test]
fn a_warning_is_told_to_each_writer_once_for_a_file() {
    let temp = TempDir::new("pre-write-warned");
    let repo = repo(&temp);
    let told = |lines: usize, more: &str| {
        let text = "a();\n".repeat(lines) + more;
        let answer = call(&temp, &repo, "Write", &temp.path("repo/a.js"), json!({ "content": text })).run(CHECK).unwrap();
        assert!(answer.warnings.is_empty() || answer.notes.is_empty(), "{answer:?}");
        answer.warnings.contains("exceeds soft limit")
    };
    assert!(told(400, ""));
    assert!(!told(410, ""), "another count alone is no news");
    assert!(told(410, &"// line\n".repeat(12)), "a long comment is");
}

/// The exclusions of a file are worked out once, not once a line.
#[test]
fn a_long_stylesheet_is_judged_in_time_and_its_markers_hold() {
    // Room for a debug build on a loaded machine; a line worked out against every other takes minutes.
    const MOST: std::time::Duration = std::time::Duration::from_secs(3);
    let temp = TempDir::new("pre-write-long");
    let repo = repo(&temp);
    let mut text = ".a { color: red; }\n".repeat(6000);
    text.push_str("// claude-kit-ignore-start magic-numbers\na { top: 9001px; }\nb { top: 9001px; }\nc { top: 9001px; }\n// claude-kit-ignore-end\n");
    let file = temp.path("repo/long.scss");
    let write = |text: &str| call(&temp, &repo, "Write", &file, json!({ "content": text }));
    let started = std::time::Instant::now();
    let answer = write(&text).run(CHECK).unwrap();
    let took = started.elapsed();
    assert!(!answer.is_refusal(), "{:?}", answer.refusal);
    assert!(took < MOST, "{took:?}");
    text.push_str("d { top: 9002px; }\ne { top: 9002px; }\nf { top: 9002px; }\n");
    let refused = write(&text).run(CHECK).unwrap().refusal.expect("refused");
    assert!(refused.contains("9002px used 3") && !refused.contains("9001px"), "{refused}");
}

/// A deliberate difference from the JavaScript: the path is classified as the file it leads to.
#[test]
fn a_climb_out_of_a_vendored_folder_is_judged() {
    let temp = TempDir::new("pre-write-climb");
    let repo = repo(&temp);
    for (file, refused) in [("repo/node_modules/../src/a.js", true), ("repo/node_modules/x/a.js", false)] {
        let answer = call(&temp, &repo, "Write", &temp.path(file), json!({ "content": "wait(5000);\n" })).run(CHECK).unwrap();
        assert_eq!(answer.is_refusal(), refused, "{file}");
    }
}

/// Vendored source is not judged, yet the commit guard knows the writer's files by these records (KIT-T2434).
#[test]
fn a_vendored_file_is_recorded_as_the_sessions_write() {
    let temp = TempDir::new("pre-write-vendored");
    let repo = repo(&temp);
    let file = temp.write("repo/rust/vendor/lib/src/op.rs", "fn a() {}\n");
    let built = call(&temp, &repo, "Edit", &file, json!({ "old_string": "a()", "new_string": "b()" })).build();
    assert!(!CHECK.run(&built).unwrap().is_refusal());
    let turns = kit_store::turn_state::TurnStore { dir: temp.path("state"), uid: None, dry_run: false };
    let tree = kit_base::paths::git_root_of_file(&file, &built.env);
    assert_eq!(kit_store::frameworks::turn_writes::session_writes(&turns, &tree, "s"), ["rust/vendor/lib/src/op.rs"]);
}

#[test]
fn the_ordinary_edit_keeps_its_budget_and_records_a_prediction() {
    let temp = TempDir::new("pre-write-cost");
    let repo = repo(&temp);
    let file = temp.write("repo/a.js", "export const A = 1;\n");
    let edit = json!({ "old_string": "A = 1", "new_string": "A = 2" });
    let started = std::time::Instant::now();
    let built = call(&temp, &repo, "Edit", &file, edit.clone()).build();
    CHECK.run(&built).unwrap();
    println!("pre-write: {} program starts, {:?} for one edit", built.env.starts(), started.elapsed());
    let answer = call(&temp, &repo, "Edit", &file, edit).assert_within(CHECK, CHECK.budget()).unwrap();
    assert!(!answer.is_refusal(), "{:?}", answer.refusal);
    let ledger: String = std::fs::read_dir(temp.path("state"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("toolwrites"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(ledger.contains("a.js"), "{ledger}");
}
