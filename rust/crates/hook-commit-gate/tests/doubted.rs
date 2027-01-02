//! Two sessions work in the kit's checkout and their shell calls run at the same time, so a file that changed meanwhile is
//! credited to both. Who may commit it (KIT-T2461). Commands are text only and never run.

use hook_commit_gate::CHECK;
use hook_shell_writes::CHECK as CREDIT;
use kit_store::checkout_holder::{holders_dir, Beat, Holders};
use kit_store::frameworks::turn_writes::record_session_path;
use tree_changes::testing::Repo;

const FILES: [&str; 2] = ["agents/one.md", "agents/two.md"];
const BY_NAME: &str = "git commit -m \"change KIT-T1\" -- agents/one.md agents/two.md";

/// The kit's checkout with two committed files and a second live session, `S2`.
fn kit() -> Repo {
    let repo = Repo::new();
    repo.write("package.json", "{ \"name\": \"claude-kit\" }\n");
    FILES.iter().for_each(|file| repo.write(file, "old\n"));
    repo.commit();
    let now_ms = kit_base::Clock::system().now_ms;
    Holders { dir: holders_dir(&repo.env) }.beat(&Beat { tree: &repo.root(), session: "S2", now_ms, ..Beat::default() });
    repo
}

/// `S1` rewrites the files with a script while a call of `S2` runs.
fn rewritten_beside(repo: &Repo, theirs: &str) {
    let other = repo.start(CREDIT, "S2", theirs);
    repo.call(CREDIT, "node scripts/sync.mjs", || FILES.iter().for_each(|file| repo.write(file, "new\n")));
    other.end(CREDIT);
}

/// The refusal, "" when the commit passes.
fn judged(repo: &Repo, session: &str, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", session, "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

const ANOTHERS: &str = "uncommitted changes from another live session";

#[test]
fn a_writer_commits_by_name_what_its_script_wrote_while_another_sessions_call_ran() {
    for theirs in ["node other.mjs", "cargo build"] {
        let repo = kit();
        rewritten_beside(&repo, theirs);
        assert_eq!(judged(&repo, "S1", BY_NAME), "", "beside {theirs}");
    }
}

#[test]
fn a_commit_that_does_not_name_the_files_is_still_refused() {
    let repo = kit();
    rewritten_beside(&repo, "node other.mjs");
    for command in ["git commit -m \"change KIT-T1\" -- agents", "git commit -m \"change KIT-T1\" -- .", "git commit -am \"change KIT-T1\""] {
        assert!(judged(&repo, "S1", command).contains(ANOTHERS), "{command}");
    }
}

#[test]
fn a_refused_folder_commit_says_which_files_pass_by_name() {
    let repo = kit();
    rewritten_beside(&repo, "node other.mjs");
    let folder = "git commit -m \"change KIT-T1\" -- agents";
    let refused = judged(&repo, "S1", folder);
    assert!(refused.contains("2 of them are credited to this session as well") && refused.contains("  agents/one.md agents/two.md"), "{refused}");

    // A file the other session surely wrote is not offered.
    let repo = kit();
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S2", "x", ""));
    record_session_path(&turns, &repo.root(), FILES[0], "S2", &repo.env);
    rewritten_beside(&repo, "node other.mjs");
    let refused = judged(&repo, "S1", folder);
    assert!(refused.contains("1 of them are credited") && refused.contains("\n  agents/two.md\n"), "{refused}");
}

#[test]
fn a_file_the_other_session_surely_wrote_is_still_its_own() {
    // Its Edit of the file came before the calls that ran together.
    let repo = kit();
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S2", "x", ""));
    record_session_path(&turns, &repo.root(), FILES[0], "S2", &repo.env);
    rewritten_beside(&repo, "node other.mjs");
    let refused = judged(&repo, "S1", BY_NAME);
    assert!(refused.contains(ANOTHERS) && refused.contains(FILES[0]) && !refused.contains("      agents/two.md"), "{refused}");

    // Its own call changed them while nothing ran beside it.
    let repo = kit();
    let alone = repo.start(CREDIT, "S2", "node other.mjs");
    FILES.iter().for_each(|file| repo.write(file, "theirs\n"));
    alone.end(CREDIT);
    assert!(judged(&repo, "S1", BY_NAME).contains(ANOTHERS));
}

#[test]
fn a_session_with_no_credit_for_the_file_is_still_refused() {
    let repo = kit();
    rewritten_beside(&repo, "node other.mjs");
    let now_ms = kit_base::Clock::system().now_ms;
    Holders { dir: holders_dir(&repo.env) }.beat(&Beat { tree: &repo.root(), session: "S1", now_ms, ..Beat::default() });
    assert!(judged(&repo, "S3", BY_NAME).contains(ANOTHERS));
}

#[test]
fn a_sure_write_that_was_committed_since_holds_nothing() {
    let repo = kit();
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S2", "x", ""));
    record_session_path(&turns, &repo.root(), FILES[0], "S2", &repo.env);
    repo.write(FILES[0], "theirs\n");
    repo.commit();
    rewritten_beside(&repo, "node other.mjs");
    assert_eq!(judged(&repo, "S1", BY_NAME), "");
}
