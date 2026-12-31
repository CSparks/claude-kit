//! A commit in a repository the same command makes in a new temp folder is no commit of the project the command starts
//! in. Commands are text only and never run.

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

/// The refusal, "" when the commit passes, in a project with a changed file no message cites.
fn judged(command: &str) -> String {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.git(&["add", "--", "src/a.mjs"]);
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

#[test]
fn a_commit_in_a_new_temp_repository_is_not_judged_as_the_project() {
    for command in [
        "T=$(mktemp -d); cd $T; git init -q; git commit -qm seed",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && git add -A && git commit -qm seed",
        "T=$(mktemp -d)\ncd \"${T}\"\ngit init -q\ngit commit -am one\ngit commit -am two",
        "cargo check && T=\"$(mktemp -d)\" && cd $T && git init -q && git commit -qm seed",
        // As an agent sent it: subfolders, output redirected and a pipe.
        "T=$(mktemp -d); cd $T; git init -q r; cd r; git config user.email a@b; mkdir -p .ai/tickets; echo x > .ai/tickets/a.md; git add -A; git commit -qm seed; cd .ai; echo y >> tickets/a.md; git --literal-pathspecs add -- tickets/a.md; echo \"add exit $?\"; git status --porcelain | cat",
    ] {
        assert_eq!(judged(command), "", "{command}");
    }
}

#[test]
fn a_commit_the_line_may_make_in_the_project_is_still_refused() {
    for command in [
        "git commit -m x",
        "T=$(mktemp -d); git commit -m x; cd $T; git commit -m y",
        "R=$PWD; T=$(mktemp -d); cd $T; cd $R; git commit -m x",
        "T=$(mktemp -d); cd $T; cd -; git commit -m x",
        "T=$(mktemp -d); false && cd $T; git commit -m x",
        "T=$(mktemp -d); rmdir $T; cd $T; git commit -m x",
    ] {
        assert!(judged(command).contains("BLOCKED"), "passed unjudged: {command}");
    }
}
