//! A session whose process runs no hooks records no write and no call: its transcript is what says it wrote a file.

use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::hand_writes;
use serde_json::{json, Value};
use tree_changes::testing::Repo;

const NEW: &str = "export const a = 9;\n";
const LONG_AGO: &str = "2000-01-01T00:00:00.000Z";

/// One Edit or Write of another writer's transcript: the request at `asked`, the result at `landed`.
struct Row<'a> {
    transcript: &'a str,
    rel: &'a str,
    tool: &'a str,
    text: &'a str,
    asked: String,
    landed: Option<String>,
    failed: bool,
}

fn now(repo: &Repo) -> String {
    repo.event("PostToolUse", "S1", "x", "").iso_now()
}

/// The path as a harness on this machine writes it, which need not be how git names the root.
fn harness_path(repo: &Repo, rel: &str) -> String {
    let path = format!("{}/{rel}", repo.root());
    if cfg!(windows) { path.replace('/', "\\").to_uppercase() } else { path }
}

fn leave(repo: &Repo, row: &Row) {
    let field = if row.tool == "Write" { "content" } else { "new_string" };
    let input = json!({ "file_path": harness_path(repo, row.rel), field: row.text });
    let use_block = json!({ "type": "tool_use", "id": "toolu_1", "name": row.tool, "input": input });
    let line = |at: &str, block: Value| format!("{}\n", json!({ "timestamp": at, "message": { "content": [block] } }));
    let mut lines = line(&row.asked, use_block);
    if let Some(at) = &row.landed {
        lines += &line(at, json!({ "type": "tool_result", "tool_use_id": "toolu_1", "is_error": row.failed }));
    }
    repo.dir.write(&format!("claude/projects/other-repo/{}", row.transcript), &lines);
}

fn told(repo: &Repo, action: impl FnOnce()) -> String {
    repo.call(CHECK, "node publish.js", action).0.refusal.unwrap_or_default()
}

fn held(repo: &Repo) -> Vec<String> {
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    hand_writes(&turns, &repo.root(), "S1")
}

#[test]
fn a_file_another_writer_saved_without_hooks_is_not_named() {
    let repo = Repo::new();
    let asked = now(&repo);
    let text = told(&repo, || {
        for (transcript, rel, tool) in [("s9/subagents/agent-x.jsonl", "src/a.mjs", "Edit"), ("s8.jsonl", "src/new.mjs", "Write")] {
            repo.write(rel, NEW);
            leave(&repo, &Row { transcript, rel, tool, text: NEW, asked: asked.clone(), landed: Some(now(&repo)), failed: false });
        }
    });
    assert_eq!(text, "");
    assert!(held(&repo).is_empty());
}

#[test]
fn a_transcript_that_does_not_account_for_the_file_excuses_nothing() {
    let other = "export const other = 1;\n";
    let longer = format!("{NEW}export const b = 1;\n");
    // transcript, tool, text, result: its age, or none at all, and whether the tool refused.
    let cases: [(&str, &str, &str, Option<bool>, bool); 6] = [
        ("s9.jsonl", "Edit", NEW, Some(false), false),
        ("s9.jsonl", "Edit", NEW, None, false),
        ("s9.jsonl", "Edit", NEW, Some(true), true),
        ("s9.jsonl", "Edit", other, Some(true), false),
        ("s9.jsonl", "Write", &NEW[..NEW.len() - 2], Some(true), false),
        ("S1.jsonl", "Edit", NEW, Some(true), false),
    ];
    for (transcript, tool, text, landed, failed) in cases {
        let repo = Repo::new();
        let answer = told(&repo, || {
            repo.write("src/a.mjs", if tool == "Write" { &longer } else { NEW });
            let landed = landed.map(|recent| if recent { now(&repo) } else { LONG_AGO.to_string() });
            leave(&repo, &Row { transcript, rel: "src/a.mjs", tool, text, asked: LONG_AGO.to_string(), landed, failed });
        });
        assert!(answer.contains("src/a.mjs"), "{transcript} {tool} {text:?} {failed}: {answer}");
    }
}

/// An Edit says only what it put in, so a file that still holds that text reads as the other writer's.
#[test]
fn a_file_that_holds_what_the_other_edit_put_in_is_taken_as_theirs() {
    let repo = Repo::new();
    let answer = told(&repo, || {
        repo.write("src/a.mjs", &format!("// more\n{NEW}"));
        leave(&repo, &Row { transcript: "s9.jsonl", rel: "src/a.mjs", tool: "Edit", text: NEW, asked: now(&repo), landed: Some(now(&repo)), failed: false });
    });
    assert_eq!(answer, "");
}
