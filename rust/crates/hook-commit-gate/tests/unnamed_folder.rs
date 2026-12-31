//! A commit whose `git -C` names its folder by something only the shell knows is judged in the folder the line stands
//! in, whatever the line sets a variable to. Commands are text only and never run.

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

fn changed() -> Repo {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo
}

/// The refusal, "" when the commit passes.
fn judged(repo: &Repo, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

#[test]
fn a_commit_in_a_folder_only_the_shell_knows_is_judged_where_the_line_stands() {
    let repo = changed();
    let other = repo.dir.path("other");
    std::fs::create_dir_all(&other).expect("a folder outside the repo");
    let mut commands: Vec<String> = [
        "R=$PWD; git -C $R commit -am x",
        "git -C \"$R\" commit -am x",
        "git -C \"${R}/deeper\" commit -am x",
        "git -C $R -C . commit -am x",
        "git -C ~/game commit -am x",
        "git -C ../rep? commit -am x",
        "git -C $(git rev-parse --show-toplevel) commit -am x",
        "git -C \"$(git rev-parse --show-toplevel)\" commit -am x",
        "git -C `git rev-parse --show-toplevel` commit -am x",
        "git -C $R commit -m x -- src/a.mjs",
        "git -C $R add src/a.mjs && git -C $R commit -m x",
        "git -C $(pwd) add src/a.mjs && git -C $(pwd) commit -m x",
        // The path is read from the folder the variable names, which is likely the top.
        "cd src && git -C $R commit -m x -- src/a.mjs",
        "cd src && git -C $R add src/a.mjs && git -C $R commit -m x",
        "for R in .; do git -C $R commit -am x; done",
        "bash -c 'git -C $R commit -am x'",
    ]
    .map(str::to_string)
    .to_vec();
    commands.push(format!("R='{other}'; git -C $R commit -am x"));
    commands.push(format!("R='{other}'; git -C \"$R\" add src/a.mjs && git -C \"$R\" commit -m x"));
    let passed: Vec<&String> = commands.iter().filter(|command| !judged(&repo, command).contains("BLOCKED")).collect();
    assert!(passed.is_empty(), "passed unjudged: {passed:#?}");
    assert_eq!(judged(&repo, &format!("git -C '{other}' commit -am x")), "", "a folder written out is the one judged");
}

#[test]
fn a_commit_not_judged_in_time_is_refused_in_a_folder_only_the_shell_knows_too() {
    let late = CHECK.at_limit(&changed().event("PreToolUse", "S1", "commit", "git -C $R commit -am x")).refusal;
    assert!(late.expect("refused").contains("could not be checked"));
}
