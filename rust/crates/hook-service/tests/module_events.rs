//! The hooks module sends a tool's event only when a hook is wired to it. What it knows of the hooks is written from
//! hook-core here, and this test prints what the file has to hold when the two differ.

use std::collections::BTreeSet;
use std::fs;

use hook_core::{wiring, Event};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../hooks/service-module/wiring.js");
const TOOL_EVENTS: [Event; 3] = [Event::PreToolUse, Event::PostToolUse, Event::PostToolUseFailure];

/// The tools an event has hooks for, `None` for every tool.
fn tools(event: Event) -> Option<BTreeSet<&'static str>> {
    if !wiring::hooks_for(event, "a tool no line names").is_empty() {
        return None;
    }
    let named = wiring::wired().filter(|line| line.event == event).flat_map(|line| line.matcher.split('|'));
    let tools: BTreeSet<&str> = named.filter(|tool| !wiring::hooks_for(event, tool).is_empty()).collect();
    for tool in &tools {
        assert!(tool.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "{event}: {tool} is a pattern, no name of a tool");
    }
    Some(tools)
}

fn list<T: std::fmt::Display>(names: impl IntoIterator<Item = T>) -> String {
    format!("[{}]", names.into_iter().map(|name| format!("'{name}'")).collect::<Vec<_>>().join(", "))
}

fn expected() -> String {
    let wired: String = TOOL_EVENTS.iter().map(|event| format!("  {event}: {},\n", tools(*event).map_or("null".to_string(), list))).collect();
    let plain = list(Event::ALL.into_iter().filter(|event| event.plain_text_is_context()));
    let none = list(Event::ALL.into_iter().filter(|event| !event.carries_context()));
    format!(
        "// What the module has to know of the hooks, made from rust/crates/hook-core (src/wiring.rs, src/payload.rs):
// `cargo test -p hook-service --test module_events` prints this file when the two differ.

/** The tools the hooks of each tool event are wired to, null for every tool. */
export const WIRED_TOOLS = {{
{wired}}}

/** The events whose plain output reaches the agent. */
export const PLAIN_IS_CONTEXT = {plain}

/** The events with no way to give the agent a text but a refusal. */
export const NO_CONTEXT = {none}
"
    )
}

#[test]
fn the_module_sends_the_tools_that_have_hooks_and_no_other() {
    let held = fs::read_to_string(FILE).unwrap_or_default().replace("\r\n", "\n");
    let expected = expected();
    assert!(held == expected, "hooks/service-module/wiring.js has to hold:\n{expected}");
}

#[test]
fn every_event_has_hooks() {
    for event in Event::ALL {
        assert!(wiring::wired().any(|line| line.event == event), "{event} is sent for nothing");
    }
}
