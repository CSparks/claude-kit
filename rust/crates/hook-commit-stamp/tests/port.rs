use hook_commit_stamp::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_parity::{node, Pair};
use kit_base::{exec, Env};
use kit_store::store_writes::{stamp_of, verbs_left};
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
    hydrate(&repo.path(""), &repo.path("db.sqlite"));
    repo
}

fn hydrate(root: &str, db: &str) {
    node(
        "const { execFileSync } = await import('node:child_process'); execFileSync('node', ['scripts/hydrate-db.mjs', '--root', input.root, '--db', input.db]); print(true);",
        &json!({ "root": root, "db": db }),
    );
}

fn call(repo: &TempDir, command: &str) -> TestCall {
    let event = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": command } });
    TestCall::new(event)
        .cwd(&repo.path(""))
        .env("CLAUDE_KIT_DB", &repo.path("db.sqlite"))
        .env("CLAUDE_KIT_REGISTRY", &repo.path("registry.json"))
        .env("PATH", Env::from_process().get("PATH").unwrap_or(""))
}

/// The stamp is a write of the store like a verb's, recorded so the check of shell calls does not name it.
#[test]
fn a_stamp_is_recorded_as_a_write_of_the_store() {
    let repo = repo();
    let file = repo.path(".ai/tickets/KIT-T001-a.md");
    let before = stamp_of(&file);
    let test = call(&repo, "git commit -m x").env("CLAUDE_KIT_TURN_STATE", &repo.path("state"));
    test.run(CHECK).expect("stamps");
    let built = call(&repo, "").env("CLAUDE_KIT_TURN_STATE", &repo.path("state")).build();
    assert!(verbs_left(&tree_changes::turns_of(&built), &file, before, stamp_of(&file), 0));
}

#[test]
fn a_commit_stamps_each_ticket_it_implements_once() {
    let repo = repo();
    let ticket = || std::fs::read_to_string(repo.path(".ai/tickets/KIT-T001-a.md")).expect("the ticket");
    let first = call(&repo, "git commit -m x").run(CHECK).expect("stamps");
    assert!(first.notes.contains("KIT-T001: landed "), "{first:?}");
    assert!(first.warnings.contains("KIT-T009: no ticket file found"), "{first:?}");
    let stamped = ticket();
    assert!(stamped.contains("(landed) ") && stamped.contains("one thing (implements KIT-T001, KIT-T009)"), "{stamped}");
    call(&repo, "git commit -m x").run(CHECK).expect("again");
    assert_eq!(ticket(), stamped);
}

#[test]
fn the_stamped_ticket_reads_as_the_hook_stamps_it() {
    let mut pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T001-a.md", TICKET);
        side.write("repo/a.rs", "one\n");
    });
    for side in &mut pair.sides {
        side.git(&["add", "a.rs"]);
        side.git(&["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-qm", "one (implements KIT-T001)"]);
        let db = format!("{}/../db.sqlite", side.repo);
        hydrate(&side.repo, &db);
        side.env.set("CLAUDE_KIT_DB", &db);
    }
    pair.compare(CHECK, |side| json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "Bash", "tool_input": { "command": "git commit -m one" } }));
    // Each fixture's commit has its own sha and minute.
    let blanked = |repo: &str| {
        let text = std::fs::read_to_string(format!("{repo}/.ai/tickets/KIT-T001-a.md")).expect("the ticket");
        let lines = text.lines().map(|line| match line.split_once("] (landed) ") {
            Some((_, rest)) => rest.split_once(' ').map_or("", |(_, subject)| subject).to_string(),
            None => line.to_string(),
        });
        lines.collect::<Vec<_>>()
    };
    let [javascript, rust] = [&pair.sides[0], &pair.sides[1]].map(|side| blanked(&side.repo));
    assert!(javascript.iter().any(|l| l == "one (implements KIT-T001)"), "{javascript:?}");
    assert_eq!(rust, javascript);
}

#[test]
fn a_dry_run_and_any_other_command_start_nothing() {
    let repo = TempDir::new("stamp-none");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    for command in ["cargo check", "git status", "git commit --dry-run", "echo commit"] {
        call(&repo, command).assert_within(CHECK, Budget::ORDINARY).expect("judged");
    }
}
