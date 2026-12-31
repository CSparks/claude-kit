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
fn a_manifest_that_a_call_points_at_the_legacy_folder_is_named_and_held() {
    let repo = Repo::new();
    let manifest = |more: &str| format!("[dependencies]\nold = {{ path = \"legacy/old\" }}\n{more}");
    repo.write("Cargo.toml", &manifest(""));
    repo.commit();
    assert_eq!(told(&repo, "cargo add serde", || repo.write("Cargo.toml", &manifest("serde = \"1\"\n"))), "", "the entry was there");
    let text = told(&repo, "cargo add --path legacy/x", || repo.write("Cargo.toml", &manifest("x = { path = \"legacy/x\" }\n")));
    assert!(text.contains("points into the frozen legacy folder") && text.contains("Cargo.toml"), "{text}");
    let new = told(&repo, "npm init -y", || repo.write("web/package.json", "{ \"dependencies\": { \"x\": \"file:../legacy/x\" } }\n"));
    assert!(new.contains("web/package.json"), "{new}");
    assert_eq!(held(&repo), ["Cargo.toml", "web/package.json"]);
}

#[test]
fn a_file_an_edit_accounts_for_is_not_named() {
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
}

/// The commit gate judged the commit before the call wrote the file, so the commit accounts for nothing (KIT-D219).
#[test]
fn a_file_a_call_wrote_and_committed_is_named_and_held() {
    let repo = Repo::new();
    let landing = || {
        repo.write("src/a.mjs", NEW);
        repo.write("src/b.mjs", "export const b = 9;\n");
        repo.record_edit("src/b.mjs");
        repo.remove("legacy/old.mjs");
        repo.commit();
    };
    let text = told(&repo, "node scratch.js && git commit -am x", landing);
    assert!(text.contains("src/a.mjs") && text.contains("legacy/old.mjs") && !text.contains("src/b.mjs"), "{text}");
    assert_eq!(held(&repo), ["src/a.mjs", "legacy/old.mjs"]);
    let put_back = || repo.write("src/a.mjs", NEW);
    assert_eq!(told(&repo, "node restore.js", put_back), "", "the text HEAD holds");
}

#[test]
fn what_a_moved_head_brought_in_from_others_is_not_named() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "-b", "theirs"]);
    repo.write("src/a.mjs", NEW);
    repo.commit();
    repo.git(&["checkout", "-q", "-"]);
    repo.write("src/own.mjs", "export const own = 1;\n");
    repo.commit();
    std::thread::sleep(std::time::Duration::from_millis(60));
    let merged = || {
        repo.git(&["merge", "-q", "--no-edit", "theirs"]);
        repo.write("src/b.mjs", "export const b = 9;\n");
        repo.commit();
    };
    let text = told(&repo, "node land.js", merged);
    assert!(text.contains("src/b.mjs") && !text.contains("src/a.mjs"), "{text}");
    assert_eq!(told(&repo, "node land.js", || repo.git(&["checkout", "-q", "theirs~1"])), "");
    assert_eq!(told(&repo, "node land.js", || repo.git(&["cherry-pick", "theirs"])), "");
}

#[test]
fn an_interrupted_call_ends_when_its_agent_starts_the_next_one() {
    let repo = Repo::new();
    // A session of its own: a call another test starts in the same session would end this one.
    repo.start(CHECK, "FMT", "cargo fmt");
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert_eq!(told(&repo, "node scratch.js", || repo.write("src/a.mjs", NEW)), "", "the formatter may still run");
    repo.start(CHECK, "FMT", "cargo build");
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(told(&repo, "node scratch.js", || repo.write("src/b.mjs", NEW)).contains("src/b.mjs"));
}

/// The second call of a message is judged while the first still runs (KIT-T2652).
#[test]
fn a_call_with_another_behind_it_in_its_message_runs_until_its_own_end() {
    let repo = Repo::new();
    let mine = repo.start(CHECK, "ALONE", "builds --run \"node x.js\"");
    let patch = repo.start(CHECK, "PAIR", "git apply x.patch");
    repo.start(CHECK, "PAIR", "cargo build");
    std::thread::sleep(std::time::Duration::from_millis(60));
    repo.write("src/a.mjs", NEW);
    assert!(patch.end(CHECK).0.refusal.is_none(), "either call may have done it");
    assert_eq!(mine.end(CHECK).0.refusal, None);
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
    repo.dir.write("codex/sessions/2026/12/24/a.jsonl", &log(&format!("{}-2", repo.root())));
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

/// The shell reads the file behind `<`; it is no command.
#[test]
fn a_verb_that_takes_its_text_from_a_file_is_still_that_verb() {
    let edit = |repo: &Repo| repo.write(".ai/tickets/T-1.md", "two\n");
    for command in [
        "t notes T-1 \"$(< target/t-1-notes.md)\" && q code x --dir .ai/tickets/T-1.md",
        "t notes T-1 \"`< target/t-1-notes.md`\" && q code x --dir .ai/tickets/T-1.md",
        "t edit T-1 --section Notes 0< target/n.md && q code x --dir .ai/tickets/T-1.md",
    ] {
        let repo = with_verbs();
        assert_eq!(told(&repo, command, || edit(&repo)), "", "{command}");
    }
}

/// A repo whose calls can name the kit's `t`.
fn with_verbs() -> Repo {
    let mut repo = Repo::new();
    repo.dir.write("kit/bin/t", "");
    repo.kit_root = repo.dir.path("kit");
    repo
}

#[test]
fn a_hand_write_that_reads_a_file_through_the_shell_is_still_named() {
    for command in [
        "t notes T-1 \"$(< target/n.md)\" && sed -i s/one/two/ .ai/tickets/T-1.md",
        "< target/n.md sed -i s/one/two/ .ai/tickets/T-1.md",
        "cat < target/n.md > .ai/tickets/T-1.md",
        "python - < fix.py .ai/tickets/T-1.md",
        "cat <> .ai/tickets/T-1.md",
        "echo \"$(< target/n.md; python fix.py)\" .ai/tickets/T-1.md",
        "cat <(python fix.py) .ai/tickets/T-1.md",
    ] {
        let repo = with_verbs();
        let text = told(&repo, command, || repo.write(".ai/tickets/T-1.md", "two\n"));
        assert!(text.contains("check-id store-shell-write"), "{command}: {text}");
    }
}

const TICKET: &str = "---\nid: T-001\ntitle: one\ntype: bug\nstatus: todo\n---\n\n## Notes\n";

/// A repo with a ticket the kit's own `t` can write.
fn with_ticket() -> Repo {
    let repo = with_verbs();
    repo.write(".ai/config.yml", "key: T\n");
    repo.write(".ai/tickets/T-001.md", TICKET);
    repo.commit();
    repo
}

/// Runs this checkout's `t.mjs` in the repo, as a shell call would.
fn t(repo: &Repo, args: &[&str]) {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/t.mjs");
    let ran = std::process::Command::new("node").arg(script).args(args).current_dir(repo.root()).env_clear().envs(repo.env.iter()).output().expect("node runs");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}

fn add_by_hand(repo: &Repo) {
    let held = fs::read_to_string(repo.dir.path("repo/.ai/tickets/T-001.md")).expect("the ticket is there");
    repo.write(".ai/tickets/T-001.md", &format!("{held}by hand\n"));
}

/// The verb records what it wrote, so no spelling of the call matters.
#[test]
fn what_a_verb_wrote_is_not_named_however_the_call_spells_it() {
    for command in [
        "node scripts/t.mjs notes T-001 x && git add .ai/tickets/T-001.md && git commit -q -m y",
        "node \"C:/kit/scripts/t.mjs\" notes T-001 \"$(cat target/n.md)\" && sed -n 1p .ai/tickets/T-001.md | node x.js",
        "node \"$T\" notes T-001 x && python count.py .ai/tickets/T-001.md",
    ] {
        let repo = with_ticket();
        let text = told(&repo, command, || {
            t(&repo, &["notes", "T-001", "first"]);
            t(&repo, &["notes", "T-001", "second"]);
        });
        assert_eq!(text, "", "{command}");
    }
}

#[test]
fn a_hand_edit_in_the_same_call_as_a_verb_is_still_named() {
    let command = "node x.js .ai/tickets/T-001.md";
    let note = |repo: &Repo| t(repo, &["notes", "T-001", "a note"]);
    let orders: [fn(&Repo, &dyn Fn(&Repo)); 3] = [
        |repo, note| {
            add_by_hand(repo);
            note(repo);
        },
        |repo, note| {
            note(repo);
            add_by_hand(repo);
        },
        |repo, note| {
            note(repo);
            add_by_hand(repo);
            note(repo);
        },
    ];
    for (order, act) in orders.into_iter().enumerate() {
        let repo = with_ticket();
        let text = told(&repo, command, || act(&repo, &note));
        assert!(text.contains("check-id store-shell-write") && text.contains(".ai/tickets/T-001.md"), "order {order}: {text}");
    }
    // A record of an earlier call accounts for nothing in a later one.
    let repo = with_ticket();
    assert_eq!(told(&repo, command, || note(&repo)), "");
    let text = told(&repo, command, || repo.write(".ai/tickets/T-001.md", TICKET));
    assert!(text.contains("check-id store-shell-write"), "{text}");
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
fn no_program_starts_unless_the_index_leaves_it_open_and_then_one() {
    let repo = Repo::new();
    assert_eq!(repo.call(CHECK, "node scratch.js", || {}).1, 0);
    assert_eq!(repo.call(CHECK, "node scratch.js", || repo.write(".ai/notes.md", "x")).1, 0);
    assert_eq!(repo.call(CHECK, "node scratch.js", || repo.write("target/x.rs", "x")).1, 0);
    let edit = || {
        repo.write("src/b.mjs", NEW);
        repo.record_edit("src/b.mjs");
    };
    assert_eq!(repo.call(CHECK, "node scratch.js", edit).1, 0);
    let changed = || {
        repo.write("src/a.mjs", NEW);
        repo.write("src/new.mjs", NEW);
        repo.remove("legacy/old.mjs");
    };
    assert_eq!(repo.call(CHECK, "node scratch.js", changed).1, 0);
    repo.git(&["add", "src/a.mjs"]);
    std::thread::sleep(std::time::Duration::from_millis(60));
    let (answer, starts) = repo.call(CHECK, "node scratch.js", || repo.write("src/a.mjs", NEW));
    assert!(answer.refusal.is_some_and(|text| text.contains("src/a.mjs")), "staged and not committed");
    assert_eq!(starts, 1);
    // A file git stores in another form than it lies in the tree.
    let filtered = Repo::new();
    filtered.write(".gitattributes", "*.mjs ident\n");
    assert_eq!(filtered.call(CHECK, "node scratch.js", || filtered.write("src/a.mjs", NEW)).1, 1);
}
