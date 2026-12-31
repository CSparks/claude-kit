//! `q records` on a Claude home of its own: a session, its agent and a second project.

mod machine;

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use kit_base::iso_time::iso_string;
use machine::{write, Machine};

const HOUR_MS: i64 = 3_600_000;

fn hours_ago(hours: i64) -> String {
    iso_string(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 - hours * HOUR_MS)
}

fn call(at: &str, id: &str, tool: &str, input: &str) -> String {
    format!(r#"{{"type":"assistant","timestamp":"{at}","message":{{"model":"opus","content":[{{"type":"tool_use","id":"{id}","name":"{tool}","input":{{"command":"{input}"}}}}]}}}}"#)
}

fn result(at: &str, id: &str, text: &str, failed: bool) -> String {
    format!(r#"{{"type":"user","timestamp":"{at}","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","content":"{text}","is_error":{failed}}}]}}}}"#)
}

fn home(name: &str) -> Machine {
    let machine = Machine::empty(name);
    let (old, new) = (hours_ago(5), hours_ago(1));
    let hook = format!(r#"{{"type":"attachment","timestamp":"{new}","attachment":{{"type":"hook_success","hookName":"PreToolUse:Bash","hookEvent":"PreToolUse"}}}}"#);
    let own = [call(&old, "a", "Bash", "ls old"), result(&old, "a", "listed", false), call(&new, "b", "Bash", "node x"), result(&new, "b", "no such file", true), hook, "{ broken".to_string()];
    write(&machine.0.join("claude/projects/D--road/11111111-aaaa.jsonl"), &format!("{}\n", own.join("\n")));
    write(&machine.0.join("claude/projects/D--road/11111111-aaaa/subagents/agent-ab12.jsonl"), &format!("{}\n", call(&new, "c", "Edit", "of the agent")));
    write(&machine.0.join("claude/projects/D--sea/22222222-bbbb.jsonl"), &format!("{}\n", call(&new, "d", "Read", "sail")));
    machine
}

/// Exit code, output and what is said beside it.
fn ask(machine: &Machine, line: &str) -> (i32, String, String) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_kit-q"));
    program.arg("records").args(line.split(' ').filter(|word| !word.is_empty())).current_dir(&machine.0);
    program.env("PATH", "").env("CLAUDE_HOME", machine.0.join("claude")).env_remove("CLAUDE_CONFIG_DIR").env("CLAUDE_KIT_REGISTRY", machine.0.join("registry.json"));
    let out = program.output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

fn rows(machine: &Machine, line: &str) -> Vec<String> {
    let (code, said, beside) = ask(machine, line);
    assert_eq!(code, 0, "{line}: {beside}");
    let mut rows: Vec<String> = said.lines().map(str::to_string).collect();
    assert!(rows.pop().is_some_and(|last| last.contains("times in UTC")), "{line}: {said}");
    rows
}

#[test]
fn records_are_chosen_by_type_tool_hook_time_and_text() {
    let machine = home("records-chosen");
    let (code, said, beside) = ask(&machine, "11111111");
    assert_eq!((code, said.lines().count()), (0, 6), "{said}");
    assert!(beside.contains("1 line(s) are no record"), "{beside}");
    let bash = rows(&machine, "11111111 --tool Bash");
    assert!(bash.len() == 4 && bash[1].contains("listed"), "calls and their results: {bash:?}");
    assert_eq!(rows(&machine, "11111111 --tool Bash --type assistant").len(), 2);
    assert_eq!(rows(&machine, "11111111 --tool Bash --type assistant --since 2h").len(), 1);
    let failed = rows(&machine, "11111111 --failed");
    assert!(failed.len() == 1 && failed[0].contains("user Bash FAILED  no such file"), "{failed:?}");
    assert_eq!(rows(&machine, "11111111 --type hook_success --hook PreToolUse").len(), 1);
    assert_eq!(rows(&machine, "11111111 --match ^node\\s").len(), 1);
    let late = rows(&machine, "11111111 --since 2h --tool Bash");
    assert!(late.len() == 2 && late[1].contains("no such file"), "{late:?}");
}

#[test]
fn transcripts_are_named_by_id_file_or_project_and_agents_on_request() {
    let machine = home("records-named");
    assert_eq!(rows(&machine, "--type assistant").len(), 3, "the last day, sessions alone");
    assert_eq!(rows(&machine, "--type assistant --agents").len(), 4);
    assert_eq!(rows(&machine, "--type assistant --project SEA").len(), 1);
    assert_eq!(rows(&machine, "ab12").len(), 1);
    assert_eq!(rows(&machine, "11111111 --agents --type assistant").len(), 3);
    assert_eq!(rows(&machine, "claude/projects/D--sea/22222222-bbbb.jsonl").len(), 1);
    let (code, _, beside) = ask(&machine, "nobody");
    assert!(code != 0 && beside.contains("begins with 'nobody'"), "{beside}");
}

#[test]
fn records_are_counted_and_printed_as_they_are() {
    let machine = home("records-counted");
    assert_eq!(rows(&machine, "--agents --type assistant --by tool"), ["       2  Bash", "       1  Edit", "       1  Read"]);
    assert_eq!(rows(&machine, "11111111 --by hour").len(), 2);
    let (_, counted, _) = ask(&machine, "11111111 --by type --json");
    let counted: serde_json::Value = serde_json::from_str(&counted).unwrap();
    assert!(counted.as_array().unwrap().contains(&serde_json::json!({ "key": "attachment/hook_success", "count": 1 })), "{counted}");
    let (_, raw, _) = ask(&machine, "11111111 --tool Bash --type assistant --limit 1 --json");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&raw).unwrap()["message"]["content"][0]["input"]["command"], "node x", "the newest");
    let (code, _, beside) = ask(&machine, "--by colour");
    assert!(code != 0 && beside.contains("--by does not take 'colour'") && beside.contains("usage: q records"), "{beside}");
}
