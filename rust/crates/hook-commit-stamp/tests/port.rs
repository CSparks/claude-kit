use hook_commit_stamp::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_parity::node;
use kit_base::{exec, Env};
use serde_json::json;

const TICKET: &str = "---\nid: KIT-T001\ntype: feature\nstatus: doing\ntitle: a\n---\n\n## History\n- [2026-01-01 00:00] (status) doing\n";

fn repo() -> TempDir {
    let repo = TempDir::new("stamp");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    repo.write(".ai/tickets/KIT-T001-a.md", TICKET);
    repo.write("a.rs", "one\n");
    let git = |args: &[&str]| assert!(exec::git_try(args, &repo.path(""), &Env::from_process()).ok, "git {args:?}");
    git(&["init", "-q"]);
    git(&["add", "a.rs"]);
    git(&["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-qm", "one thing (implements KIT-T001, KIT-T009)"]);
    node(
        "const { execFileSync } = await import('node:child_process'); execFileSync('node', ['scripts/hydrate-db.mjs', '--root', input.root, '--db', input.db]); print(true);",
        &json!({ "root": repo.path(""), "db": repo.path("db.sqlite") }),
    );
    repo
}

fn call(repo: &TempDir, command: &str) -> TestCall {
    let event = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": command } });
    TestCall::new(event)
        .cwd(&repo.path(""))
        .env("CLAUDE_KIT_DB", &repo.path("db.sqlite"))
        .env("CLAUDE_KIT_REGISTRY", &repo.path("registry.json"))
        .env("PATH", Env::from_process().get("PATH").unwrap_or(""))
}

#[test]
fn a_commit_stamps_each_ticket_it_implements_once() {
    let repo = repo();
    let ticket = || std::fs::read_to_string(repo.path(".ai/tickets/KIT-T001-a.md")).expect("the ticket");
    let first = call(&repo, "git commit -m x").run(CHECK).expect("stamps");
    assert!(first.notes.contains("KIT-T001: landed "), "{first:?}");
    assert!(first.notes.contains("KIT-T009: no ticket file found"), "{first:?}");
    let stamped = ticket();
    assert!(stamped.contains("(landed) ") && stamped.contains("one thing (implements KIT-T001, KIT-T009)"), "{stamped}");
    call(&repo, "git commit -m x").run(CHECK).expect("again");
    assert_eq!(ticket(), stamped);
}

#[test]
fn a_dry_run_and_any_other_command_start_nothing() {
    let repo = TempDir::new("stamp-none");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    for command in ["cargo check", "git status", "git commit --dry-run", "echo commit"] {
        call(&repo, command).assert_within(CHECK, Budget::ORDINARY).expect("judged");
    }
}
