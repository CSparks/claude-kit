//! The core's tables and its merge, held against the JavaScript they were taken from. Needs `node` on PATH.

use std::io::Write;
use std::process::{Command, Stdio};

use hook_core::merge::{merge, Row};
use hook_core::riders::RIDERS;
use hook_core::testing::TempDir;
use hook_core::{strictness, wiring, Event, Outcome};
use kit_base::exec::git_try;
use kit_base::Env;
use serde_json::{json, Map, Value};

/// Runs a module of the kit's repo that reads `input` from standard input and writes JSON.
fn node(code: &str, input: &Value) -> Value {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", code])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node");
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let done = child.wait_with_output().unwrap();
    assert!(done.status.success());
    serde_json::from_slice(&done.stdout).expect("JSON")
}

#[test]
fn the_wiring_table_is_the_wiring_file() {
    // The committed file: the one in the checkout holds no line while the hooks are switched off.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let committed = git_try(&["show", "HEAD:hooks/hooks.json"], root, &Env::from_process());
    assert!(committed.ok, "{}", committed.out);
    let dir = TempDir::new("wiring");
    let code = "import { wiredHooks } from './hooks/lib/shared-run/shell-checks-list.mjs'; import { readFileSync } from 'node:fs';
        const file = JSON.parse(readFileSync(0, 'utf8'));
        process.stdout.write(JSON.stringify(wiredHooks(file).map((w) => [w.event, w.matcher || '', w.script, w.args.join(' ')])));";
    // The files' order of events and of same-matcher groups is no part of the table; the order within an event is.
    let theirs = node(code, &json!(dir.write("hooks.json", &committed.out)));
    for event in Event::ALL {
        let theirs: Vec<Value> = theirs.as_array().unwrap().iter().filter(|w| w[0] == event.name()).cloned().collect();
        let ours: Vec<Value> = wiring::wired()
            .filter(|w| w.event == event)
            .map(|w| json!([event.name(), w.matcher, format!("{}.mjs", w.hook), if w.rules_apart { "--rules-apart" } else { "" }]))
            .collect();
        assert_eq!(ours, theirs, "{event}");
    }
}

#[test]
fn the_riders_and_habits_are_the_javascripts() {
    let code = "import { RIDERS } from './hooks/lib/riders.mjs'; import { HABITS } from './hooks/lib/refused-habits.mjs';
        process.stdout.write(JSON.stringify([RIDERS.map((r) => [r.event, r.carrier, r.script, r.everyMs ?? null]), Object.entries(HABITS)]));";
    let theirs = node(code, &Value::Null);
    let riders: Vec<Value> = RIDERS
        .iter()
        .map(|r| json!([r.event.name(), format!("{}.mjs", r.carrier), format!("{}.mjs", r.hook), r.every.map(|every| every.as_millis() as u64)]))
        .collect();
    assert_eq!(json!([riders, strictness::HABITS]), theirs);
}

fn row(hook: &str, rider: bool, status: i32, stdout: &str, stderr: &str) -> Row {
    Row { hook: hook.into(), rider, outcome: Outcome { status, stdout: stdout.into(), stderr: stderr.into() } }
}

fn output(fields: Value) -> String {
    let mut output = Map::from_iter([("hookEventName".to_string(), json!("PreToolUse"))]);
    output.extend(fields.as_object().unwrap().clone());
    json!({ "hookSpecificOutput": output }).to_string()
}

#[test]
fn outcomes_merge_as_the_shell_checks_merge() {
    let input = json!({ "command": "ls", "description": "list", "timeout": 5 });
    let tagged = output(json!({ "updatedInput": { "command": "ls", "description": "[Opus] list", "timeout": 5 } }));
    let wrapped = output(json!({ "updatedInput": { "command": "nice ls", "description": "list", "timeout": 5 }, "additionalContext": "wrapped" }));
    let told = json!({ "systemMessage": "for Chris", "hookSpecificOutput": { "hookEventName": "PreToolUse", "additionalContext": "third" } }).to_string();
    let cases = [
        vec![],
        vec![row("a", false, 0, "", ""), row("b", false, 0, "", "")],
        vec![row("a", false, 0, &wrapped, ""), row("b", false, 0, "", "a note")],
        vec![row("a", false, 0, &wrapped, "one"), row("b", false, 0, &tagged, "two\n"), row("c", false, 0, "plain", "")],
        vec![row("a", false, 0, &told, ""), row("b", true, 0, "rider text\n", ""), row("c", false, 0, &wrapped, "")],
        vec![row("a", false, 0, &told, "noted"), row("b", false, 2, "lost", "refused by b"), row("c", true, 0, " rider says \n", ""), row("d", false, 2, "", "and by d\n")],
        vec![row("a", false, 1, "", "a crashed\n"), row("b", false, 0, "plain\n", "")],
        vec![row("a", false, 1, "", "a crashed\n"), row("b", false, 0, &wrapped, "")],
        vec![row("a", false, 1, "", "a crashed\n"), row("b", false, 2, "", "refused")],
        vec![row("a", false, 0, "[1]", ""), row("b", false, 0, "{}", "")],
    ];
    let sent: Vec<Vec<Value>> = cases
        .iter()
        .map(|rows| {
            let one = |r: &Row| {
                let mut value = json!({ "script": r.hook, "status": r.outcome.status, "stdout": r.outcome.stdout, "stderr": r.outcome.stderr });
                if r.rider {
                    value["rider"] = json!("a");
                }
                value
            };
            rows.iter().map(one).collect()
        })
        .collect();
    let code = "import { mergeResults } from './hooks/lib/shared-run/merge.mjs'; import { readFileSync } from 'node:fs';
        const { cases, input } = JSON.parse(readFileSync(0, 'utf8'));
        process.stdout.write(JSON.stringify(cases.map((rows) => mergeResults(rows, input))));";
    let theirs = node(code, &json!({ "cases": sent, "input": input }));
    for (i, rows) in cases.iter().enumerate() {
        let ours = merge(Event::PreToolUse, rows, input.as_object().unwrap());
        assert_eq!(json!({ "status": ours.status, "stdout": ours.stdout, "stderr": ours.stderr }), json!({ "status": theirs[i]["status"], "stdout": theirs[i]["stdout"], "stderr": theirs[i]["stderr"] }), "case {i}");
    }
}

#[test]
fn plain_text_of_a_prompt_event_joins_the_context_as_riders_join_theirs() {
    let told = json!({ "systemMessage": "for Chris", "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": "third" } }).to_string();
    let rows = [row("a", false, 0, "plain line\n", ""), row("b", true, 0, &told, "")];
    let sent: Vec<&str> = rows.iter().map(|r| r.outcome.stdout.as_str()).collect();
    let code = "import { mergeStdout } from './hooks/lib/riders.mjs'; import { readFileSync } from 'node:fs';
        process.stdout.write(mergeStdout(JSON.parse(readFileSync(0, 'utf8'))));";
    let ours = merge(Event::UserPromptSubmit, &rows, &Map::new());
    assert_eq!(serde_json::from_str::<Value>(&ours.stdout).unwrap(), node(code, &json!(sent)));

    let both = [row("a", false, 0, "a\n", ""), row("b", false, 0, "b\n", "")];
    assert_eq!(merge(Event::SessionStart, &both, &Map::new()).stdout, "a\nb\n");
    let blocked = [row("a", false, 2, "", "stop"), row("b", false, 0, "read this\n", "")];
    assert_eq!(merge(Event::UserPromptSubmit, &blocked, &Map::new()).stderr, "stop\nread this");
}
