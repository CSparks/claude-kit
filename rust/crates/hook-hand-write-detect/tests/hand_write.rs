//! What a shell call is told about the files it changed, and what it is never told.

use std::fs;

use hook_core::testing::TempDir;
use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::hand_writes;
use tree_changes::testing::Repo;

const NEW: &str = "export const a = 9;\n";

/// What the agent reads after `command` ran and `action` changed the files, "" for nothing.
fn told(repo: &Repo, command: &str, action: impl FnOnce()) -> String {
    repo.call(CHECK, command, action).0.refusal.unwrap_or_default()
}

fn held(repo: &Repo) -> Vec<String> {
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    hand_writes(&turns, &repo.root(), "S1")
}

#[test]
fn a_source_file_written_by_a_call_is_named_and_held_at_the_commit() {
    let repo = Repo::new();
    let text = told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW));
    assert!(text.contains("check-id source-shell-write") && text.contains("src/a.mjs") && text.contains("through Edit or Write"), "{text}");
    assert_eq!(held(&repo), ["src/a.mjs"]);
    assert!(told(&repo, "node noop.js", || {}).is_empty(), "a dirty file the next call leaves alone");
    assert!(told(&repo, "node again.js", || repo.write("src/a.mjs", "export const a = 10;\n")).contains("src/a.mjs"));
}

#[test]
fn a_write_by_a_known_tool_or_of_no_source_is_not_named() {
    let write = |repo: &Repo| repo.write("src/a.mjs", NEW);
    let cases: [(&str, &dyn Fn(&Repo)); 9] = [
        ("cargo fmt", &write),
        ("npm run format", &write),
        ("git checkout -- src/a.mjs", &write),
        ("git status --short | head -5", &write),
        ("cat src/b.mjs | grep export", &write),
        ("cargo test -p x > target/t.log 2>&1", &write),
        ("node build.js", &|repo| repo.write("target/debug/out.rs", "x")),
        ("node build.js", &|repo| repo.write("out.json", "{}")),
        ("rm src/a.mjs", &|repo| repo.remove("src/a.mjs")),
    ];
    for (command, action) in cases {
        let repo = Repo::new();
        assert_eq!(told(&repo, command, || action(&repo)), "", "{command}");
        assert!(held(&repo).is_empty(), "{command}");
    }
}

#[test]
fn a_file_put_in_by_a_move_is_named_and_one_moved_inside_the_repo_is_not() {
    let repo = Repo::new();
    let outside = TempDir::new("outside");
    let draft = outside.write("c.mjs", NEW);
    std::thread::sleep(std::time::Duration::from_millis(60));
    let text = told(&repo, "mv /tmp/c.mjs src/c.mjs", || fs::rename(&draft, repo.dir.path("repo/src/c.mjs")).unwrap());
    assert!(text.contains("src/c.mjs"), "{text}");
    let within = || fs::rename(repo.dir.path("repo/src/b.mjs"), repo.dir.path("repo/src/d.mjs")).unwrap();
    assert_eq!(told(&repo, "mv src/b.mjs src/d.mjs", within), "");
}

#[test]
fn a_file_an_edit_or_a_commit_accounts_for_is_not_named() {
    let repo = Repo::new();
    let text = told(&repo, "node scratch.js", || {
        repo.write("src/b.mjs", "export const b = 9;\n");
        repo.record_edit("src/b.mjs");
        repo.write("src/a.mjs", NEW);
    });
    assert!(text.contains("src/a.mjs") && !text.contains("src/b.mjs"), "{text}");

    let rewritten = Repo::new();
    let after_edit = told(&rewritten, "node scratch.js", || {
        rewritten.write("src/a.mjs", "export const a = 7;\n");
        rewritten.record_edit("src/a.mjs");
        rewritten.write("src/a.mjs", NEW);
    });
    assert!(after_edit.contains("src/a.mjs"), "another text than the Edit's is not the Edit's");

    let landed = Repo::new();
    let landing = || {
        landed.write("src/a.mjs", NEW);
        landed.commit();
    };
    assert_eq!(told(&landed, "node scratch.js", landing), "");
    let put_back = || landed.write("src/a.mjs", NEW);
    assert_eq!(told(&landed, "node restore.js", put_back), "", "the text HEAD holds");
}

#[test]
fn nobody_is_blamed_for_a_file_another_call_may_have_changed() {
    let repo = Repo::new();
    let theirs = repo.start(CHECK, "S2", "node other.js");
    assert_eq!(told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW)), "", "either call may have done it");
    assert_eq!(theirs.end(CHECK).0.refusal, None);
    assert!(held(&repo).is_empty());

    let named = Repo::new();
    let theirs = named.start(CHECK, "S2", "node other.js");
    let text = told(&named, "sed -i s/1/9/ src/a.mjs", || named.write("src/a.mjs", NEW));
    assert!(text.contains("src/a.mjs"), "only this call names the file");
    assert_eq!(theirs.end(CHECK).0.refusal, None, "the call that does not name it");

    let formatter = Repo::new();
    let fmt = formatter.start(CHECK, "S2", "cargo fmt");
    assert_eq!(told(&formatter, "python read.py src/a.mjs", || formatter.write("src/a.mjs", NEW)), "", "a formatter ran beside it");
    fmt.end(CHECK);
}

#[test]
fn a_build_or_an_ended_call_beside_it_excuses_nothing() {
    let repo = Repo::new();
    let build = repo.start(CHECK, "S2", "cargo test --workspace");
    let formatter = repo.start(CHECK, "S3", "cargo fmt");
    formatter.end(CHECK);
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW)).contains("src/a.mjs"));
    build.end(CHECK);
}

#[test]
fn a_codex_session_at_work_in_the_repo_leaves_the_writer_unknown() {
    let repo = Repo::new();
    let log = |cwd: &str| format!("{{\"timestamp\":\"2999-01-01T00:00:00.000Z\",\"payload\":{{\"cwd\":\"{cwd}\"}}}}\n");
    repo.dir.write("codex/sessions/2026/12/24/a.jsonl", &log("/elsewhere"));
    assert!(!told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW)).is_empty());
    repo.dir.write("codex/sessions/2026/12/24/b.jsonl", &log(&repo.root().replace('/', "\\\\")));
    assert_eq!(told(&repo, "node scratch.js", || repo.write("src/b.mjs", NEW)), "");
}

#[test]
fn frozen_code_is_held_when_changed_or_removed_and_may_be_moved_in() {
    let repo = Repo::new();
    let text = told(&repo, "node scratch.js", || repo.write("legacy/old.mjs", NEW));
    assert!(text.contains("check-id legacy-freeze") && text.contains("undo your change") && !text.contains("source-shell-write"), "{text}");
    assert_eq!(held(&repo), ["legacy/old.mjs"]);
    let removed = Repo::new();
    assert!(told(&removed, "rm legacy/old.mjs", || removed.remove("legacy/old.mjs")).contains("legacy/old.mjs"));
    let moved_in = Repo::new();
    let action = || fs::rename(moved_in.dir.path("repo/src/b.mjs"), moved_in.dir.path("repo/legacy/b.mjs")).unwrap();
    assert_eq!(told(&moved_in, "mv src/b.mjs legacy/b.mjs", action), "");
}

#[test]
fn the_work_store_is_named_only_to_the_one_call_that_names_it() {
    let edit = |repo: &Repo| repo.write(".ai/tickets/T-1.md", "two\n");
    let repo = Repo::new();
    let text = told(&repo, "sed -i s/one/two/ .ai/tickets/T-1.md", || edit(&repo));
    assert!(text.contains("check-id store-shell-write") && text.contains(".ai/tickets/T-1.md") && text.contains("t, cap, rem"), "{text}");
    assert!(held(&repo).is_empty(), "no Edit could clear it");
    assert_eq!(told(&Repo::new(), "node scratch.js", || {}), "");
    let verb = Repo::new();
    assert_eq!(told(&verb, "node scratch.js", || edit(&verb)), "", "it may be a hook's write");
    let beside = Repo::new();
    let other = beside.start(CHECK, "S2", "cargo test");
    assert_eq!(told(&beside, "sed -n 1p .ai/tickets/T-1.md | node x.js", || edit(&beside)), "", "another call ran");
    other.end(CHECK);
}

#[test]
fn the_registry_file_is_compared_for_a_call_that_names_it() {
    let repo = Repo::new();
    let file = repo.dir.write("claude-kit-projects.json", "{}");
    let write = || fs::write(&file, "{\"projects\":{}}").unwrap();
    assert!(told(&repo, "node -e x ~/.claude/claude-kit-projects.json", write).contains("check-id registry-write"));
    assert_eq!(told(&repo, "node -e x ~/.claude/claude-kit-projects.json", || {}), "");
}

#[test]
fn an_exclusion_lifts_it_and_a_repo_without_a_store_is_left_alone() {
    let repo = Repo::new();
    repo.write(".claude-kit-ignore.yaml", "source-shell-write:\n  - \"src/**\"\n");
    assert_eq!(told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW)), "");
    let plain = Repo::bare();
    assert_eq!(told(&plain, "node scratch.js", || plain.write("x.mjs", NEW)), "");
}

#[test]
fn a_call_nothing_was_noted_for_is_let_go() {
    let repo = Repo::new();
    repo.write("src/a.mjs", NEW);
    let orphan = repo.event("PostToolUse", "S1", "never-started", "node scratch.js");
    assert_eq!(CHECK.run(&orphan).unwrap().refusal, None);
    let refused = repo.start(CHECK, "S1", "node scratch.js");
    CHECK.call_refused(&refused.event("PreToolUse"));
    repo.write("src/b.mjs", NEW);
    assert_eq!(refused.end(CHECK).0.refusal, None);
    assert!(!CHECK.at_limit(&refused.event("PreToolUse")).is_refusal() && !CHECK.at_limit(&refused.event("PostToolUse")).is_refusal());
}

#[test]
fn no_program_starts_unless_an_unexplained_file_changed_and_then_one() {
    let repo = Repo::new();
    assert_eq!(repo.call(CHECK, "node scratch.js", || {}).1, 0);
    assert_eq!(repo.call(CHECK, "node scratch.js", || repo.write(".ai/notes.md", "x")).1, 0);
    assert_eq!(repo.call(CHECK, "node scratch.js", || repo.write("target/x.rs", "x")).1, 0);
    let edit = || {
        repo.write("src/b.mjs", NEW);
        repo.record_edit("src/b.mjs");
    };
    assert_eq!(repo.call(CHECK, "node scratch.js", edit).1, 0);
    assert_eq!(repo.call(CHECK, "node scratch.js", || repo.write("src/a.mjs", NEW)).1, 1);
}
