//! A `git add` or `git commit` whose folder is not a literal path is refused; one that is literal is judged by its own
//! root. Commands are text only and never run. The forms of a path are listed in the unit tests of `named_folder`.

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

const UNWRITTEN: &str = "something other than a literal path after -C";

fn changed() -> Repo {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo
}

/// The refusal, "" when the command passes.
fn judged(repo: &Repo, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

#[test]
fn a_folder_that_is_not_a_literal_path_is_refused() {
    let repo = changed();
    let other = repo.dir.path("other");
    let commands = [
        format!("R='{other}'; git -C $R commit -am x"),
        format!("cd '{other}' && git -C \"$R\" commit -am x"),
        "git -C $(git rev-parse --show-toplevel) commit -am x".to_string(),
        "git -C \"`pwd`\" commit -am x".to_string(),
        "git -C 're'p* commit -am x".to_string(),
        "git --git-dir=.git --work-tree=. commit -am x".to_string(),
        "GIT_DIR=.git git commit -am x".to_string(),
        "ls | xargs -I % git -C % commit -am x".to_string(),
        "git -C $R add src/a.mjs".to_string(),
        "bash -c \"git -C '$R' commit -am x\"".to_string(),
    ];
    for command in &commands {
        assert!(judged(&repo, command).contains(UNWRITTEN), "{command}");
        let late = CHECK.at_limit(&repo.event("PreToolUse", "S1", "commit", command)).refusal;
        assert!(late.unwrap_or_default().contains(UNWRITTEN), "past the limit: {command}");
    }
}

#[test]
fn a_literal_folder_is_judged_by_its_own_root() {
    let repo = changed();
    let other = repo.dir.path("other one");
    std::fs::create_dir_all(&other).expect("a folder outside the repo");
    let slashed = repo.root().replace('\\', "/");
    assert_eq!(judged(&repo, &format!("git -C '{other}' commit -am x")), "");
    for path in [format!("'{slashed}'"), format!("\"{slashed}\""), "src/..".to_string()] {
        let refused = judged(&repo, &format!("git -C {path} commit -am x"));
        assert!(refused.contains("BLOCKED") && !refused.contains(UNWRITTEN), "{path}: {refused}");
    }
}
