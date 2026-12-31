//! Lines that may still commit outside the folder they make. Commands are text only and never run.

use super::*;

const LINE: &str = "T=$(mktemp -d) && cd \"$T\" && git init -q && git commit -m x";

fn holds(command: &str) -> bool {
    holds_every_commit(command, "bash", &Env::from_process())
}

#[test]
fn a_plain_line_that_enters_the_folder_it_makes_holds_its_commits() {
    for command in [
        LINE,
        "Tmp_1=$(mktemp -d) && cd \"$Tmp_1\" && git init -q -b main && git commit --allow-empty -m \"seed (KIT-T1); done\"",
        "T=$(mktemp -d) && cd \"$T\" && git init && git config user.email a@b && mkdir -p .ai/tickets && echo x > .ai/tickets/a.md && echo a > \"${T}/.gitignore\" && touch b && git add -A && git commit -qm seed && echo \"$T\" && true && git status --porcelain",
    ] {
        assert!(holds(command), "{command}");
    }
    assert!(!holds_every_commit(LINE, "powershell", &Env::from_process()));
}

/// Every step of a scratch line may look harmless and still send git to another repository.
#[test]
fn a_step_that_points_git_elsewhere_is_no_step_of_a_scratch_line() {
    for step in [
        "cd /d/dev/game",
        "git -C /d/dev/game add a",
        "git --git-dir=/d/dev/game/.git add a",
        "git config alias.add '!cd /d/dev/game; git commit'",
        "git config core.worktree /d/dev/game",
        "git config --global user.name x",
        "git worktree add r",
        "echo 'gitdir: /d/dev/game/.git' > .git",
        "echo /d/dev/game/.GIT > .\"git\"/commondir",
        "echo x > .gi?/commondir",
        "echo x > .{git,b}/commondir",
        "printf x > >(git -C r commit)",
        "GIT_DIR=x true",
        "export GIT_DIR=x",
        "true | cd r",
        "true & true",
        "true || true",
        "",
    ] {
        let line = format!("T=$(mktemp -d) && cd \"$T\" && git init -q && {step} && git commit -m x");
        assert!(!holds(&line), "{line}");
    }
    none_holds(&[
        "GIT_DIR=$(mktemp -d) && cd \"$GIT_DIR\" && git init -q && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && mkdir objects refs && git init -q && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q --separate-git=/d/dev/game/.git && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q /d/dev/game && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && git status",
        "true && T=$(mktemp -d) && cd \"$T\" && git init -q && git commit -m x",
        "(T=$(mktemp -d) && cd \"$T\" && git init -q && git commit -m x)",
    ]);
}

#[test]
fn any_other_way_out_of_the_folder_leaves_the_commit_to_be_judged() {
    for command in [
        "git commit -m x",
        "T=$(mktemp -d); cd $T; git status",
        // Before the move, or after a way back.
        "T=$(mktemp -d); git commit -m x; cd $T; git commit -m y",
        "R=$PWD; T=$(mktemp -d); cd $T; cd $R; git commit -m x",
        "T=$(mktemp -d); cd $T; cd -; git commit -m x",
        "T=$(mktemp -d); cd $T; cd; git commit -m x",
        "T=$(mktemp -d); cd $T; cd ../../w; git commit -m x",
        "T=$(mktemp -d); cd $T; cd D:/dev/game; git commit -m x",
        "T=$(mktemp -d); cd $T; cd /d/dev/game; git commit -m x",
        "T=$(mktemp -d); pushd $T; popd; git commit -m x",
        "T=$(mktemp -d); cd $T; \\c\"d\" \"$OLDPWD\"; git commit -m x",
        // Git sent elsewhere.
        "R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x",
        "T=$(mktemp -d); cd $T; git --git-dir=$OLDPWD/.git commit -m x",
        "T=$(mktemp -d); cd $T; git -c core.worktree=$OLDPWD commit -m x",
        "T=$(mktemp -d); cd $T; GIT_DIR=$OLDPWD/.git git commit -m x",
        "T=$(mktemp -d); cd $T; echo \"gitdir: $OLDPWD/.git\" > .git; git commit -m x",
        "T=$(mktemp -d); cd $T; bash -c 'cd $OLDPWD; git commit -m x'",
        "T=$(mktemp -d); cd $T; echo \"$(cd $OLDPWD; git commit -m x)\"; git commit -m y",
        "T=$(mktemp -d); cd $T; ln -s $OLDPWD r; cd r; git commit -m x",
        "T=$(mktemp -d); cd $T; eval \"$BACK\"; git commit -m x",
        // A move that may not run, or to a folder that may be another.
        "T=$(mktemp -d); false && cd $T; git commit -m x",
        "false && T=$(mktemp -d); cd \"$T\"; git commit -m x",
        "T=$(mktemp -d); if false; then cd $T; fi; git commit -m x",
        "(T=$(mktemp -d); cd $T); git commit -m x",
        "T=$(mktemp -d); cd $T & git commit -m x",
        "T=$(mktemp -d); cd $T || true; git commit -m x",
        "T=$(mktemp -d); rmdir $T; cd $T; git commit -m x",
        "T=$(mktemp -d); T=.; cd $T; git commit -m x",
        "T=$(mktemp -d); read T < f; cd $T; git commit -m x",
        "T=$(mktemp -d); cd '$T'; git commit -m x",
        "export TMPDIR=$PWD; T=$(mktemp -d); cd $T; git commit -m x",
        "T=$(mktemp -d -p .); cd $T; git commit -m x",
        "mktemp() { pwd; }; T=$(mktemp -d); cd $T; git commit -m x",
        "T=$(mktemp -d); cd $T/r; git commit -m x",
    ] {
        assert!(!holds(command), "{command}");
    }
}

fn none_holds(commands: &[&str]) {
    let passed: Vec<&&str> = commands.iter().filter(|command| holds(command)).collect();
    assert!(passed.is_empty(), "{passed:#?}");
}

#[test]
fn a_command_word_the_line_does_not_write_out_is_no_step_of_a_scratch_line() {
    none_holds(&[
        "C=cd; T=$(mktemp -d); cd $T; $C /d/dev/game; git commit -m x",
        "C=c; T=$(mktemp -d); cd $T; ${C}d /d/dev/game; git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && $C \"$OLDPWD\" && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && c\"d\" \"$OLDPWD\" && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && \"git\" commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && git add \"$OLDPWD\" && git commit -m x",
    ]);
}

#[test]
fn quotes_inside_a_word_hide_nothing_from_the_scratch_line() {
    none_holds(&[
        "T=$(mktemp -d); cd $T; l\"n\" -s /d/dev/game r; cd r; git commit -m x",
        "T=$(mktemp -d); cd $T; e'v'al \"$BACK\"; git commit -m x",
        "T=$(mktemp -d); cd $T; export GI\"T_DI\"R=/d/dev/game/.git; git commit -m x",
        "T=$(mktemp -d); cd $T; cmd //c \"mk\"link //D r D:/dev/game; cd r; git commit -m x",
        "T=$(mktemp -d); cd $T; powershell New-Item -ItemType SymbolicLink r -Target D:/dev/game; cd r; git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q && echo \"git\"\"dir: D:/dev/game/.git\" > .g\"it\" && git commit -m x",
    ]);
}

#[test]
fn a_step_that_runs_after_a_failed_move_is_no_scratch_line() {
    none_holds(&[
        "T=$(mktemp -d); cd $T; git init -q; git commit -m x",
        "T=$(mktemp -d) && cd \"$T\"; git init -q && git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q; git commit -m x",
        "T=$(mktemp -d) && cd \"$T\" && git init -q\ngit commit -m x",
    ]);
}

#[test]
fn a_temp_folder_inside_a_repository_is_no_scratch_folder() {
    let here = env!("CARGO_MANIFEST_DIR");
    let mut names = vec![("TMPDIR", here)];
    if cfg!(windows) {
        names.extend([("TEMP", here), ("TMP", here)]);
    }
    assert!(!holds_every_commit(LINE, "bash", &Env::from_pairs(names)));
}
