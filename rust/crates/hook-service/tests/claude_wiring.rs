//! `wiring/claude.json`, the hook lines for Claude Code, is written from hook-core: this test prints it when the two differ.
//! No session reads it. `hooks/hooks.json` of the checkout is what every running session reads, and reads again as soon as it
//! changes, so these lines are put there only once a session of its own has proved them (KIT-T2597).

use std::collections::BTreeSet;
use std::fs;

use hook_core::{wiring, Event};
use hook_service::claude::{parts_of, LINE_TIMEOUT_S};
use serde_json::{json, Value};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/wiring/claude.json");

/// The tools of an event's line, empty for every tool: a tool no hook answers to starts no program.
fn matcher(event: Event) -> String {
    if !wiring::hooks_for(event, "a tool no line names").is_empty() {
        return String::new();
    }
    let named = wiring::every_line().filter(|line| line.event == event).flat_map(|line| line.matcher.split('|'));
    let tools: BTreeSet<&str> = named.filter(|tool| !wiring::hooks_for(event, tool).is_empty()).collect();
    for tool in &tools {
        assert!(tool.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "{event}: {tool} is a pattern, no name of a tool");
    }
    tools.into_iter().collect::<Vec<_>>().join("|")
}

fn line(event: Event, part: Option<String>) -> Value {
    let args: Vec<String> = ["claude".to_string(), event.name().to_string()].into_iter().chain(part).collect();
    let mut line = json!({ "type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/bin/kit-hook", "args": args, "timeout": LINE_TIMEOUT_S });
    // A program that cannot start or crashes judged nothing either.
    if event == Event::PreToolUse {
        line["onFailure"] = "block".into();
    }
    line
}

fn expected() -> Value {
    let hooks = Event::ALL.into_iter().map(|event| {
        let of = parts_of(event);
        let lines: Vec<Value> = (1..=of).map(|number| line(event, (of > 1).then(|| format!("{number}/{of}")))).collect();
        let mut group = json!({ "hooks": lines });
        if !matcher(event).is_empty() {
            group["matcher"] = matcher(event).into();
        }
        (event.name().to_string(), json!([group]))
    });
    json!({
        "$schema": "https://json.schemastore.org/claude-code-settings.json",
        "description": "The hook lines of Claude Code: kit-hook has the hook service judge each event. An event with more to say than one line may give has several. Made from rust/crates/hook-core; cargo test -p hook-service --test claude_wiring prints it when the two differ.",
        "hooks": hooks.collect::<serde_json::Map<_, _>>(),
    })
}

#[test]
fn the_wiring_names_every_event_once_and_only_the_tools_that_have_hooks() {
    let held: Value = serde_json::from_slice(&fs::read(FILE).unwrap_or_default()).unwrap_or_default();
    assert!(held == expected(), "wiring/claude.json has to hold:\n{}", serde_json::to_string_pretty(&expected()).unwrap());
}

#[test]
fn every_event_has_hooks() {
    for event in Event::ALL {
        assert!(wiring::every_line().any(|line| line.event == event), "{event} is sent for nothing");
    }
}
