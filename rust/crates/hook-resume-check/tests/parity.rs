//! The port and hooks/resume-check.mjs on the same messages, and what an ordinary one costs.

use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, kit_root, tool_call};
use hook_resume_check::CHECK;
use kit_store::cache::testing::hydrated;
use serde_json::json;

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";
const ROSTER: &str = "{\"ts\":\"2026-01-01T00:00:00.000Z\",\"id\":\"a1\",\"status\":\"in-flight\",\"model\":\"sonnet\",\"scope\":\"general\",\"task\":\"fix KIT-T1\",\"tickets\":[\"KIT-T1\"]}\n{\"id\":\"a2\",\"status\":\"done\"}\n";
const TICKET: &str = "---\nid: KIT-T1\ntitle: t\nstatus: doing\n---\n\n## Notes\n### Handoff (a1)\nleft off\n";

#[test]
fn the_port_answers_as_the_hook_does() {
    let reports = check_cases(
        CHECK,
        |side| {
            side.write("repo/.ai/config.yml", CONFIG);
            // No ticket on the row: the fixture has no work-item database, which the port asks and the hook does not.
            side.write("repo/.ai/agents.jsonl", &ROSTER.replace("\"task\":\"fix KIT-T1\",\"tickets\":[\"KIT-T1\"]", "\"task\":\"a fix\""));
        },
        &[
            tool_call("SendMessage", json!({ "to": "a2", "message": "go on" })),
            tool_call("SendMessage", json!({ "to": " a1 ", "message": "go on" })),
            tool_call("SendMessage", json!({ "message": "to nobody" })),
        ],
    );
    for report in &reports {
        report.assert_passes();
    }
    assert!(reports[0].javascript.stderr.contains("carries no model"), "the case meant to warn does");
}

#[test]
fn a_resume_records_the_model_and_the_takeover_and_starts_no_program() {
    let repo = TempDir::new("resume");
    repo.write("repo/.ai/config.yml", CONFIG);
    repo.write("repo/.ai/agents.jsonl", ROSTER);
    repo.write("repo/.ai/tickets/KIT-T1-t.md", TICKET);
    let made = kit_base::exec::git_try(&["init", "-q"], &repo.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    let db = hydrated(&repo.path("repo"));
    let event = tool_call("SendMessage", json!({ "to": "a1", "message": "go on" }));
    let call = TestCall::new(event)
        .cwd(&repo.path("repo"))
        .kit_root(&kit_root())
        .env("CLAUDE_HOME", &repo.path("home"))
        .env("CLAUDE_KIT_DB", db.get("CLAUDE_KIT_DB").expect("the fixture database"));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
    let text = |file: &str| std::fs::read_to_string(repo.path(file)).expect("a written file");
    assert!(text("repo/.ai/agents.jsonl").contains("\"resumed\":true"));
    assert!(text("repo/.ai/reopened.jsonl").contains("KIT-T1"));
}
