//! Lines that may still commit outside the folder they make. Commands are text only and never run.

use super::*;

fn holds(command: &str) -> bool {
    holds_every_commit(command, "bash", &Env::from_process())
}

#[test]
fn a_plain_line_that_enters_the_folder_it_makes_holds_its_commits() {
    assert!(holds("T=$(mktemp -d); cd $T; git init -q r; cd r; git commit -m x; cd \"$T\"; git commit -m y"));
    assert!(!holds_every_commit("T=$(mktemp -d); cd $T; git commit -m x", "powershell", &Env::from_process()));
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

#[test]
fn a_temp_folder_inside_a_repository_is_no_scratch_folder() {
    let here = env!("CARGO_MANIFEST_DIR");
    let mut names = vec![("TMPDIR", here)];
    if cfg!(windows) {
        names.extend([("TEMP", here), ("TMP", here)]);
    }
    assert!(!holds_every_commit("T=$(mktemp -d); cd $T; git commit -m x", "bash", &Env::from_pairs(names)));
}
