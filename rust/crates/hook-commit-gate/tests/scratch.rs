//! A commit in a repository the same command makes in a new temp folder is no commit of the project the command starts
//! in, when the line has the one accepted form. Commands are text only and never run.

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

const FORM: &str = "T=$(mktemp -d) && cd \"$T\" && git init -q && ";

/// The refusal, "" when the commit passes, in a project with a changed file no message cites.
fn judged(command: &str) -> String {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.git(&["add", "--", "src/a.mjs"]);
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

#[test]
fn a_commit_in_a_new_temp_repository_is_not_judged_as_the_project() {
    for steps in ["git commit --allow-empty -qm seed", "echo x > a.md && git add -A && git commit -qm seed && git status --porcelain"] {
        assert_eq!(judged(&format!("{FORM}{steps}")), "", "{steps}");
    }
}

#[test]
fn any_other_line_is_refused_and_told_the_form() {
    for command in [
        "T=$(mktemp -d); cd $T; git init -q; git commit -m x",
        "T=$(mktemp -d); git commit -m x; cd $T; git commit -m y",
        "C=cd; T=$(mktemp -d); cd $T; $C /d/dev/game; git commit -m x",
        "T=$(mktemp -d); false && cd $T; git commit -m x",
    ] {
        let refused = judged(command);
        assert!(refused.contains("BLOCKED") && refused.contains(FORM), "{command}: {refused}");
    }
    let plain = judged("git commit -m x");
    assert!(plain.contains("BLOCKED") && !plain.contains("mktemp"), "{plain}");
}
