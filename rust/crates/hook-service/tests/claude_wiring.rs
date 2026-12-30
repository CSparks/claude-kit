//! `wiring/claude.json` and `wiring/claude-http.json`, the two ways to wire Claude Code, by a program for each event and by the
//! door, are written from hook-core: this test prints a file when it differs. No session reads them. `hooks/hooks.json` of the checkout is what every running session reads, and reads again as soon as it
//! changes, so these lines are put there only once a session of its own has proved them (KIT-T2597).

use std::collections::BTreeSet;
use std::fs;

use hook_core::{wiring, Event};
use hook_service::claude::{parts_of, LINE_TIMEOUT_S};
use serde_json::{json, Value};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/wiring/claude.json");
const OF_THE_DOOR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/wiring/claude-http.json");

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

/// The published copy's client: the plugin's own folder may be a checkout, which holds no program, and its data folder is
/// `<settings>/plugins/data/<plugin>` wherever the plugin came from.
const CLIENT: &str = "${CLAUDE_PLUGIN_DATA}/../../../claude-kit-runtime/current/bin/kit-hook";

fn door_line(event: Event, part: Option<String>) -> Value {
    if event == Event::SessionStart {
        return json!({ "type": "command", "command": CLIENT, "args": ["door", event.name(), part.unwrap()], "timeout": LINE_TIMEOUT_S });
    }
    let path = [event.name().to_string()].into_iter().chain(part).collect::<Vec<_>>().join("/");
    let mut line = json!({ "type": "http", "url": format!("http://127.0.0.1:{}/claude/{path}", hook_service::door::PORT), "timeout": LINE_TIMEOUT_S });
    if event == Event::PreToolUse {
        line["onFailure"] = "block".into();
    }
    line
}

fn expected_of_the_door() -> Value {
    let mut wiring = wired(door_line);
    let wake = json!({ "type": "command", "command": CLIENT, "args": ["door", "wake"], "timeout": 60 });
    wiring["hooks"]["UserPromptSubmit"][0]["hooks"].as_array_mut().unwrap().push(wake);
    let end = json!({ "type": "http", "url": format!("http://127.0.0.1:{}/claude/SessionEnd", hook_service::door::PORT) });
    wiring["hooks"]["SessionEnd"] = json!([{ "hooks": [end] }]);
    wiring["description"] = "The hook lines of Claude Code: each event is posted to the door of the hook service, and no program starts for a check. Claude Code sends no SessionStart by http, so a program judges that one and starts the door; one more starts it at a prompt, should it be gone, and refuses the prompt while another program has its port. Made from rust/crates/hook-core; cargo test -p hook-service --test claude_wiring prints it when the two differ.".into();
    wiring
}

fn expected() -> Value {
    wired(line)
}

fn wired(line: impl Fn(Event, Option<String>) -> Value) -> Value {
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
fn the_wiring_of_the_door_posts_every_event_but_the_start_of_a_session() {
    let held: Value = serde_json::from_slice(&fs::read(OF_THE_DOOR).unwrap_or_default()).unwrap_or_default();
    let expected = expected_of_the_door();
    assert!(held == expected, "wiring/claude-http.json has to hold:\n{}", serde_json::to_string_pretty(&expected).unwrap());
}

#[test]
fn every_event_has_hooks() {
    for event in Event::ALL {
        assert!(wiring::every_line().any(|line| line.event == event), "{event} is sent for nothing");
    }
}
