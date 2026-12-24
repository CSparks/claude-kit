//! The ported hooks. An event is answered here once every hook and rider wired to it is on this list. A hook joins the list
//! with an ordinary event in the tests below, on which its budget is proved.

use hook_core::Check;

pub fn ported() -> Vec<&'static dyn Check> {
    vec![
        hook_broken_crate_notice::CHECK,
        hook_context7_ledger::CHECK,
        hook_license_guard::CHECK,
        hook_query_gate::CHECK,
        hook_subagent_gate_guide::CHECK,
        hook_workflow_gate::CHECK,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::riders::RIDERS;
    use hook_core::testing::{TempDir, TestCall};
    use hook_core::{wiring, Budget};
    use kit_base::Env;
    use serde_json::{json, Value};

    /// The event each hook sees most, in an adopted repo.
    fn ordinary(hook: &str) -> Option<Value> {
        let event = |event: &str, tool: &str, input: Value| Some(json!({ "hook_event_name": event, "session_id": "s1", "tool_name": tool, "tool_input": input }));
        match hook {
            "broken-crate-notice" => event("PostToolUse", "Read", json!({ "file_path": "src/a.rs" })),
            "context7-ledger" => event("PostToolUse", "mcp__context7__query-docs", json!({ "libraryName": "serde", "query": "derive" })),
            "license-guard" => event("PreToolUse", "Bash", json!({ "command": "cd src && cargo check 2>&1 | tail -5" })),
            "query-gate" => event("PreToolUse", "Bash", json!({ "command": "cd src && cargo check 2>&1 | tail -5" })),
            "subagent-gate-guide" => Some(json!({ "hook_event_name": "SubagentStart", "session_id": "s1", "agent_id": "a1" })),
            "workflow-gate" => event("PreToolUse", "Workflow", json!({ "script": "return 1;" })),
            _ => None,
        }
    }

    /// Hooks that cost more than they state, and the programs they start: a fault to fix in the hook, never a place for a
    /// new one. The guide lists the tracked Cargo manifests with git at each subagent start.
    const KNOWN_OVER: [(&str, u32); 1] = [("subagent-gate-guide", 1)];

    fn allowed(check: &dyn Check) -> Budget {
        let known = KNOWN_OVER.iter().find(|(hook, _)| *hook == check.name());
        known.map_or(check.budget(), |(_, starts)| Budget { ms: 1_000, starts: *starts })
    }

    #[test]
    fn every_listed_hook_stays_within_its_budget_on_its_ordinary_event() {
        let home = TempDir::new("budget");
        home.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        let made = kit_base::exec::git_try(&["init", "-q"], &home.path("repo"), &Env::from_process());
        assert!(made.ok, "{}", made.out);
        for check in ported() {
            let event = ordinary(check.name()).unwrap_or_else(|| panic!("{} has no ordinary event here to prove its budget on", check.name()));
            let call = TestCall::new(event)
                .cwd(&home.path("repo"))
                .kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
                .env("PATH", Env::from_process().get("PATH").unwrap_or(""))
                .env("CLAUDE_HOME", &home.path("home"))
                .env("CLAUDE_KIT_TURN_STATE", &home.path("state"))
                .env("CLAUDE_KIT_BUILD_SLOT_DIR", &home.path("slots"))
                .env("CLAUDE_KIT_REGISTRY", &home.path("registry.json"))
                .env("CLAUDE_KIT_CONTEXT7_LEDGER", &home.path("ledger.jsonl"));
            let answer = call.assert_within(check, allowed(check)).unwrap_or_else(|error| panic!("{}: {error}", check.name()));
            assert!(!answer.is_refusal(), "{} refused its ordinary event: {answer:?}", check.name());
        }
    }

    #[test]
    fn every_port_is_of_a_wired_hook_or_a_rider_and_is_listed_once() {
        let names: Vec<&str> = ported().iter().map(|check| check.name()).collect();
        for name in &names {
            assert!(wiring::wired().any(|w| w.hook == *name) || RIDERS.iter().any(|r| r.hook == *name), "{name} runs on no event");
            assert_eq!(names.iter().filter(|other| *other == name).count(), 1, "{name} is listed twice");
        }
    }
}
