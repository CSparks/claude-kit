//! Hooks compared end to end, and the tool's own check that it sees a difference.

mod checks;

use checks::{big_prompt, BigAskNudge, Context7Ledger, CrateGuard, WorkflowGate};
use hook_core::{Answer, Call, Check, Verdict};
use hook_parity::{compare, Outcome, Report, Side};
use serde_json::{json, Value};

fn agrees(report: &Report) {
    if let Some(difference) = &report.first_difference {
        println!("first difference: {difference}");
    }
    assert_eq!(report.first_difference, None, "{report:#?}");
}

fn adopted(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
}

fn knowledge(side: &Side) {
    adopted(side);
    side.write("plugin/research/README.md", "| Doc | Topic |\n|---|---|\n| [Bevy](lib-bevy.md) | engine |\n");
}

fn workspace(side: &Side) {
    adopted(side);
    side.write("repo/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    side.write("repo/crates/bare/Cargo.toml", "[package]\nname = \"bare\"\n");
}

fn prompt(side: &Side, text: Value) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "session_id": "parity", "cwd": side.repo, "prompt": text })
}

fn tool(side: &Side, event: &str, name: &str, input: Value) -> Value {
    json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo, "tool_name": name, "tool_input": input })
}

#[test]
fn a_refusal_is_the_same_both_ways() {
    let script = "const a = 1;\nawait agent(a, { effort: 1 });\nawait agent(a, { model: 'sonnet', label: 'x' });";
    let report = compare(&WorkflowGate, adopted, |s| tool(s, "PreToolUse", "Workflow", json!({ "script": script })));
    agrees(&report);
    assert_eq!(report.javascript.status, 2);
    assert!(!report.launcher_only.is_empty(), "the launcher records the refusal");
    println!("launcher-only files: {:?}", report.launcher_only);
}

#[test]
fn added_context_is_the_same_both_ways() {
    let file = |s: &Side| format!("{}/crates/bare/Cargo.toml", s.repo);
    let report = compare(&CrateGuard, workspace, |s| tool(s, "PostToolUse", "Write", json!({ "file_path": file(s) })));
    agrees(&report);
    assert!(report.javascript.stdout.contains("additionalContext"), "{report:#?}");
}

#[test]
fn a_pass_is_the_same_both_ways() {
    let report = compare(&BigAskNudge, adopted, |s| prompt(s, json!("a small thing")));
    agrees(&report);
    assert_eq!(report.javascript, Outcome::default());
}

#[test]
fn a_note_is_the_same_both_ways() {
    let report = compare(&BigAskNudge, adopted, |s| prompt(s, big_prompt("Please redesign it from scratch.")));
    agrees(&report);
    assert!(report.javascript.stderr.contains("big ask detected"));
}

#[test]
fn a_written_file_is_compared() {
    let input = json!({ "libraryId": "/bevy/bevy", "query": " systems " });
    let report = compare(&Context7Ledger, knowledge, |s| tool(s, "PostToolUse", "mcp__x__context7__query-docs", input.clone()));
    agrees(&report);
    assert!(report.javascript.stderr.contains("research/lib-bevy.md"));
}

/// `big-ask-nudge` gone wrong: one word changed, or a file left behind.
struct Wrong {
    leaves_a_file: bool,
}

impl Check for Wrong {
    fn name(&self) -> &'static str {
        "big-ask-nudge"
    }

    fn check_id(&self) -> &'static str {
        "big-ask"
    }

    fn run(&self, call: &Call) -> Verdict {
        let mut answer: Answer = BigAskNudge.run(call)?;
        if self.leaves_a_file {
            std::fs::write(format!("{}/left-behind.txt", call.cwd), "x")?;
        }
        answer.notes = answer.notes.replace("one-shot", "two-shot");
        Ok(answer)
    }
}

#[test]
fn a_difference_in_text_or_file_is_reported() {
    let changed = Wrong { leaves_a_file: false };
    let report = compare(&changed, adopted, |s| prompt(s, big_prompt("Please overhaul it.")));
    let found = report.first_difference.expect("a difference");
    assert!(found.starts_with("stderr line 1:") && found.contains("two-shot"), "{found}");

    let extra = Wrong { leaves_a_file: true };
    let report = compare(&extra, adopted, |s| prompt(s, json!("small")));
    let found = report.first_difference.expect("a difference");
    assert!(found.starts_with("repo/left-behind.txt line 1:"), "{found}");
}
