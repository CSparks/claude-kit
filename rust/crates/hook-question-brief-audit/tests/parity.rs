//! The port against the JavaScript on one transcript at a Stop: a thin summary, a wait offered in it, a bundle it does
//! not explain and a sound one.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_parity::compare;
use hook_question_brief_audit::CHECK;
use serde_json::{json, Value};
use stop_fixture::{assistant, costs_little, rider, tool, user};

const SOUND: &str = "The loader stalls on start because it reads every file twice. One choice keeps the second read and costs nothing to build, and the other removes it, which takes a small change to the cache and saves about a second at each start. I recommend removing it, since each start gets faster.";

fn asked(summary: &str, option: &str, description: &str) -> Vec<Value> {
    let question = json!({ "header": "Loader", "question": "How should the loader read its files at start?", "options": [
        { "label": option, "description": description },
        { "label": "Keep both reads", "description": "Leaves the second read in place, for example on a slow disk." },
    ] });
    vec![user("go"), assistant(summary), tool("toolu_1", "AskUserQuestion", json!({ "questions": [question] })), assistant("Waiting.")]
}

/// Both refuse or both pass, with the same text but for the sentence naming the filing.
fn agreed(rows: &[Value]) -> i32 {
    let (javascript, rust) = rider(CHECK, rows, json!({}), |side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    });
    let unfiled = |text: &str| text.lines().filter(|l| !l.contains("filed") && !l.contains("Filed")).collect::<Vec<_>>().join("\n");
    assert_eq!((rust.0, unfiled(&rust.1)), (javascript.0, unfiled(&javascript.1)));
    javascript.0
}

#[test]
fn a_summary_is_judged_as_the_javascript_judges_it() {
    let remove = "(Recommended) Remove the second read";
    assert_eq!(agreed(&asked(SOUND, remove, "The loader reads each file once, for example the map.")), 0);
    assert_eq!(agreed(&asked("Loader question.", remove, "The loader reads each file once, for example the map.")), 2);
    let waits = format!("{SOUND} We can also accept a wait of 3 minutes at each start.");
    assert_eq!(agreed(&asked(&waits, remove, "The loader reads each file once, for example the map.")), 2);
    assert_eq!(agreed(&asked(SOUND, "(Recommended) Accept all three", "rename the saves; delete old logs; compress textures")), 2);
}

/// PostToolUse says its report as context on standard output.
#[test]
fn the_report_after_a_call_is_the_javascripts() {
    let rows = asked(SOUND, "(Recommended) Accept all three", "rename the saves; delete old logs; compress textures");
    let input = rows[2]["message"]["content"][0]["input"].clone();
    let report = compare(
        CHECK,
        |side| {
            side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
            side.write("t.jsonl", &rows.iter().map(|row| format!("{row}\n")).collect::<String>());
        },
        |side| {
            json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir),
                "tool_name": "AskUserQuestion", "tool_use_id": "toolu_1", "tool_input": input })
        },
    );
    report.assert_passes();
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
