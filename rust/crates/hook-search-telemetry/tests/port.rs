use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Pair, Side};
use hook_search_telemetry::CHECK;
use serde_json::{json, Value};

fn payload(side: &Side, tool: &str, input: &Value, output: &str) -> Value {
    json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": tool, "tool_input": input, "tool_response": output })
}

/// What a fixture's q-miss watch holds.
fn watched(side: &Side) -> Value {
    let state = std::path::Path::new(&side.repo).parent().expect("a fixture").join("state");
    let entries = std::fs::read_dir(state).into_iter().flatten().flatten();
    let found = entries.map(|e| e.path()).find(|p| p.to_string_lossy().contains("q-miss"));
    found.and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

/// The log rows under a folder without their times.
fn rows(logs: &str) -> Vec<Value> {
    let entries = std::fs::read_dir(logs).into_iter().flatten().flatten();
    let texts = entries.filter_map(|e| std::fs::read_to_string(e.path()).ok());
    let mut rows: Vec<Value> = texts
        .flat_map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
        .map(|line| {
            let mut row: Value = serde_json::from_str(&line).expect("a row");
            row.as_object_mut().expect("an object").remove("ts");
            row
        })
        .collect();
    rows.sort_by_key(Value::to_string);
    rows
}

#[test]
fn the_same_rows_are_logged_as_the_hook_logs() {
    let logs = TempDir::new("search-logs");
    let (javascript, rust) = (logs.path("js"), logs.path("rs"));
    let mut pair = Pair::new(|_| {});
    for (side, dir) in pair.sides.iter_mut().zip([&javascript, &rust]) {
        side.env.set("CLAUDE_KIT_SEARCH_LOG_DIR", dir);
    }
    let calls = [
        ("Bash", json!({ "command": "q code PhysicsSim --lang rust" }), "(no results)"),
        ("Bash", json!({ "command": "git log | grep fix && rg -n Foo src" }), "a"),
        ("Grep", json!({ "pattern": "Bar", "glob": "*.rs" }), "x"),
        ("Glob", json!({ "pattern": "**/*.ts", "path": ".ai" }), ""),
        ("Bash", json!({ "command": "ls" }), ""),
    ];
    for (tool, input, output) in &calls {
        let report = pair.compare(CHECK, |side| payload(side, tool, input, output));
        assert_eq!((report.rust.status, &report.rust.stdout), (report.javascript.status, &report.javascript.stdout));
    }
    let logged = rows(&rust);
    assert!(logged.len() >= 3, "{logged:?}");
    assert_eq!(logged, rows(&javascript));
}

#[test]
fn an_empty_q_is_watched_as_the_hook_watches_it() {
    let pair = Pair::new(|side| side.write("repo/.git/HEAD", "ref: refs/heads/main\n"));
    // Other terms than the q asked for, so nothing is filed.
    for (command, output) in [("node q.mjs code PhysicsSim --lang rust", "(no results)"), ("rg -n Unrelated src", "a")] {
        pair.compare(CHECK, |side| payload(side, "Bash", &json!({ "command": command }), output));
        assert_eq!(watched(&pair.sides[1]), watched(&pair.sides[0]), "{command}");
    }
    assert_eq!(watched(&pair.sides[1])["calls"], 1);
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("search");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    let call = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "cargo check" }, "tool_response": "ok" });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
