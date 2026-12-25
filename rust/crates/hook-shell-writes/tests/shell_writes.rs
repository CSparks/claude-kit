//! Which files a shell call's session is credited with, read back by the ledger's own reader.

use std::fs;

use hook_shell_writes::CHECK;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::frameworks::turn_writes::{session_write_heads, session_writes};
use tree_changes::testing::Repo;

const NEW: &str = "export const a = 9;\n";

fn credited(repo: &Repo, session: &str) -> Vec<String> {
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", session, "x", ""));
    let mut files = session_writes(&turns, &repo.root(), session);
    files.sort();
    files
}

#[test]
fn the_files_a_call_changed_are_its_sessions_and_no_others() {
    let repo = Repo::new();
    repo.write("theirs.js", "x\n");
    std::thread::sleep(std::time::Duration::from_millis(60));
    let (answer, starts) = repo.call(CHECK, "node edit.js", || {
        repo.write("src/a.mjs", NEW);
        repo.write("notes.md", "x\n");
        repo.write(".ai/tickets/T-1.md", "verb\n");
        repo.write("src/b.mjs", "export const b = 9;\n");
        repo.record_edit("src/b.mjs");
    });
    assert_eq!((answer, starts), (hook_core::Answer::pass(), 0));
    assert_eq!(credited(&repo, "S1"), ["notes.md", "src/a.mjs"]);
    assert!(credited(&repo, "S2").is_empty());
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    let heads = session_write_heads(&turns, &repo.root(), "S1");
    assert_eq!(heads["src/a.mjs"], kit_base::repo_fs::head_commit(&repo.root()));
}

#[test]
fn a_formatter_and_a_build_are_credited_and_a_reader_is_not() {
    let repo = Repo::new();
    repo.call(CHECK, "cargo fmt", || repo.write("src/a.mjs", NEW));
    repo.call(CHECK, "cargo build", || repo.write("Cargo.lock", "x"));
    assert_eq!(repo.call(CHECK, "git status", || repo.write("seen.js", "x")).1, 0);
    assert_eq!(credited(&repo, "S1"), ["Cargo.lock", "src/a.mjs"]);
}

#[test]
fn removals_and_moves_are_credited_and_claimed_and_earlier_ones_are_not() {
    let repo = Repo::new();
    repo.git(&["rm", "-q", "legacy/old.mjs"]);
    repo.call(CHECK, "git mv src/a.mjs src/c.mjs", || repo.git(&["mv", "src/a.mjs", "src/c.mjs"]));
    repo.call(CHECK, "rm src/b.mjs", || repo.remove("src/b.mjs"));
    assert_eq!(credited(&repo, "S1"), ["src/a.mjs", "src/b.mjs", "src/c.mjs"]);
    let holders = Holders { dir: holders_dir(&repo.env) };
    let claimants = holders.live_claimants(&repo.root(), kit_base::Clock::system().now_ms, true).unwrap();
    let claims: Vec<&String> = claimants[0]["claims"].as_object().unwrap().keys().collect();
    assert_eq!((claimants.len(), claims.len()), (1, 3), "{claims:?}");
}

#[test]
fn a_checkout_that_leaves_the_tree_clean_credits_nothing() {
    let repo = Repo::new();
    repo.write("src/a.mjs", NEW);
    repo.commit();
    repo.call(CHECK, "git checkout -q HEAD~1", || repo.git(&["checkout", "-q", "HEAD~1"]));
    assert!(credited(&repo, "S1").is_empty());
}

#[test]
fn a_call_that_adopts_its_repo_is_credited_with_what_it_wrote() {
    let repo = Repo::bare();
    repo.write("theirs.md", "x\n");
    std::thread::sleep(std::time::Duration::from_millis(60));
    repo.call(CHECK, "node init.mjs --here", || {
        fs::create_dir(repo.dir.path("repo/.ai")).unwrap();
        repo.write("AGENTS.md", "x\n");
    });
    assert_eq!(credited(&repo, "S1"), ["AGENTS.md"]);
    let plain = Repo::bare();
    plain.call(CHECK, "node x.js", || plain.write("x.js", "x"));
    assert!(credited(&plain, "S1").is_empty());
}

#[test]
fn a_redirect_into_another_repo_credits_the_file_there() {
    let (repo, other) = (Repo::new(), Repo::new());
    let file = other.dir.path("repo/log.txt").replace('\\', "/");
    let started = repo.start(CHECK, "S1", &format!("ls > \"{file}\""));
    other.write("log.txt", "x\n");
    started.end(CHECK);
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    assert_eq!(session_writes(&turns, &other.root(), "S1"), ["log.txt"]);
}

#[test]
fn a_submodule_moved_by_a_call_is_credited_in_the_repo_above() {
    let (repo, library) = (Repo::new(), Repo::new());
    repo.git(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", &library.root(), "lib"]);
    repo.commit();
    let move_it = || {
        repo.git(&["-C", "lib", "commit", "-q", "--allow-empty", "-m", "y"]);
    };
    repo.call(CHECK, "git -C lib checkout -q x", move_it);
    assert_eq!(credited(&repo, "S1"), ["lib"]);
}

#[test]
fn both_hooks_of_an_event_share_one_comparison() {
    let repo = Repo::new();
    let (credit, blame) = (CHECK, hook_hand_write_detect::CHECK);
    let started = repo.start(credit, "S1", "node edit.js");
    blame.run(&started.event("PreToolUse")).unwrap();
    repo.write("src/a.mjs", NEW);
    let call = started.event("PostToolUse");
    let answers = std::thread::scope(|scope| {
        let lanes = [credit, blame].map(|check| scope.spawn(|| check.run(&call).unwrap()));
        lanes.map(|lane| lane.join().unwrap())
    });
    assert!(!answers[0].is_refusal() && answers[1].is_refusal());
    assert_eq!(call.env.starts() + call.env.shared_starts(), 0);
}
