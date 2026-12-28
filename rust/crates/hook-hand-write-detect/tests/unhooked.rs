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

/// One shell call of another writer's transcript, run in `cwd`: asked at `asked`, answered at `landed` or not yet.
struct Shell<'a> {
    cwd: String,
    command: &'a str,
    asked: String,
    landed: Option<String>,
}

fn leave_shell(repo: &Repo, shell: &Shell) {
    let use_block = json!({ "type": "tool_use", "id": "toolu_2", "name": "Bash", "input": { "command": shell.command } });
    let line = |at: &str, block: Value| format!("{}\n", json!({ "timestamp": at, "cwd": shell.cwd, "message": { "content": [block] } }));
    let mut lines = line(&shell.asked, use_block);
    if let Some(at) = &shell.landed {
        lines += &line(at, json!({ "type": "tool_result", "tool_use_id": "toolu_2", "is_error": true }));
    }
    repo.dir.write("claude/projects/other-repo/s7/subagents/agent-y.jsonl", &lines);
}

const HEREDOC: &str = "cat > src/a.mjs <<'E'\nx\nE";

#[test]
fn a_file_another_writers_shell_call_wrote_without_hooks_is_not_named() {
    for answered in [true, false] {
        let repo = Repo::new();
        let asked = now(&repo);
        let text = told(&repo, || {
            repo.write("src/a.mjs", NEW);
            // Typed in another folder, entering the repo first, as a writer of another project does.
            let command = format!("cd '{}' && {HEREDOC}", repo.root());
            let landed = answered.then(|| now(&repo));
            leave_shell(&repo, &Shell { cwd: repo.dir.path("claude"), command: &command, asked: asked.clone(), landed });
        });
        assert_eq!(text, "", "{answered}");
        assert!(held(&repo).is_empty());
    }
}

#[test]
fn a_shell_call_that_cannot_have_written_the_file_excuses_nothing() {
    // this call, the other's command, whether it runs in the repo, whether it was over before the file changed.
    let cases = [
        ("node publish.js", HEREDOC, true, true),
        ("node publish.js", "cat > src/other.mjs <<'E'\nx\nE", true, false),
        ("node publish.js", "cat src/a.mjs", true, false),
        ("node publish.js", HEREDOC, false, false),
        ("node publish.js src/a.mjs", HEREDOC, true, false),
    ];
    for (own, command, inside, over) in cases {
        let repo = Repo::new();
        let asked = now(&repo);
        let answer = repo.call(CHECK, own, || {
            repo.write("src/a.mjs", NEW);
            let cwd = if inside { repo.root() } else { repo.dir.path("claude") };
            let (asked, landed) = if over { (LONG_AGO.to_string(), LONG_AGO.to_string()) } else { (asked.clone(), now(&repo)) };
            leave_shell(&repo, &Shell { cwd, command, asked, landed: Some(landed) });
        });
        let answer = answer.0.refusal.unwrap_or_default();
        assert!(answer.contains("src/a.mjs"), "{own} / {command} {inside} {over}: {answer}");
    }
}

/// Following a path asks the disk, so only a request that names a changed file is followed: thousands of saves of other
/// files in other sessions' transcripts cost a read of their rows.
#[test]
fn many_saves_of_other_files_do_not_slow_the_check() {
    let repo = Repo::new();
    let mine: Vec<String> = (0..10).map(|n| format!("src/n{n}.mjs")).collect();
    let row = |n: usize| {
        let input = json!({ "file_path": repo.dir.path("repo/src/a.mjs"), "content": "x".repeat(200) });
        let block = json!({ "type": "tool_use", "id": format!("toolu_{n}"), "name": "Write", "input": input });
        format!("{}\n", json!({ "timestamp": LONG_AGO, "message": { "content": [block] } }))
    };
    // The transcript names the files in its prose, as one that read them does.
    let prose = json!({ "timestamp": LONG_AGO, "message": { "content": [{ "type": "text", "text": mine.join(" ") }] } });
    let rows: String = std::iter::once(format!("{prose}\n")).chain((0..1000).map(row)).collect();
    let mut took = std::time::Duration::ZERO;
    let answer = told(&repo, || {
        mine.iter().for_each(|rel| repo.write(rel, NEW));
        (0..8).for_each(|n| {
            repo.dir.write(&format!("claude/projects/other-repo/s{n}.jsonl"), &rows);
        });
        let mut files = mine.clone();
        let call = repo.event("PostToolUse", "S1", "x", "node publish.js");
        let started = std::time::Instant::now();
        tree_changes::drop_saved_elsewhere(&repo.root(), &mut files, call.clock.now_ms, &call);
        took = started.elapsed();
        assert_eq!(files, mine);
    });
    assert!(answer.contains("src/n0.mjs"), "{answer}");
    // Following each save's path once for each file takes many times this.
    assert!(took.as_secs() < 2, "{took:?}");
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
