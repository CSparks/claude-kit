//! A git, node or kit call is harmless only in the exact spellings listed for it, and every way of changing an
//! environment name in front of a git call is read. The command strings are data and are never run.

use kit_base::Env;
use kit_shell::inert::git_call_policy::{git_call_problem, GitLine};
use kit_shell::inert::git_run_commands::{git_run_commands, raw_git_call};
use kit_shell::inert::kit_led::{kit_led, KitCall};
use kit_shell::inert::move_lines_call::move_lines_call;
use kit_shell::inert::node_args::{node_script_path, node_test_files};
use kit_store::turn_state::TurnStore;

fn git_problem(cmd: &str) -> String {
    let git = raw_git_call(cmd).unwrap_or_else(|| panic!("a git call: {cmd}"));
    git_run_commands(&git, false).problem
}

#[test]
fn a_git_option_not_listed_in_that_spelling_gets_no_harmless_verdict() {
    for cmd in [
        "git grep -5O x",
        "git grep --open-files x",
        "git clone --upl=x a b",
        "git push --receive-pac=x origin",
        "git send-email a.patch",
        "git log --output=src/a.rs",
        "git diff --ext-diff",
        "git commit --no-such-option",
        "git blame --contents=x a",
        "git gc --hook",
    ] {
        assert!(!git_problem(cmd).is_empty(), "{cmd}");
    }
    for cmd in [
        "git status --short --branch",
        "git log --oneline -5",
        "git log -n 3 --format=%h -- a.rs",
        "git log --since '2 days ago' --stat",
        "git diff --cached --stat HEAD~1",
        "git show -U3 HEAD:a.rs",
        "git grep -n -i -e foo -- src",
        "git grep -5 foo",
        "git fetch --prune origin",
        "git push -u origin main",
        "git pull --rebase --autostash",
        "git clone --depth 1 -b main a b",
        "git commit -q -m '-x is a message' -- a.rs",
        "git commit -F msg.txt",
        "git add -A",
        "git ls-files --others --exclude-standard",
        "git rev-parse --abbrev-ref HEAD",
        "git branch -vv",
        "git stash list",
        "git stash push -m note -- a.rs",
        "git blame -L 1,5 a.rs",
        "git rm -r --cached a",
        "git rebase --continue",
        "git checkout -- a.rs",
        "git bisect start",
    ] {
        assert_eq!(git_problem(cmd), "", "{cmd}");
    }
}

#[test]
fn an_assignment_in_front_of_a_kit_verb_gives_no_harmless_verdict() {
    let cwd = env!("CARGO_TARGET_TMPDIR").to_string();
    let env = Env::from_pairs([("HOME", cwd.as_str())]);
    let turns = TurnStore { dir: cwd.clone(), uid: None, dry_run: true };
    let call = KitCall { cwd: &cwd, kit_root: &cwd, env: &env, turns: &turns };
    for cmd in ["PATH=./x q code a", "PATH+=:./x t show a", "A=1 cap bug a", "do PATH=./x q code a", "x=1 node y.mjs"] {
        assert!(!kit_led(cmd, &call), "{cmd}");
    }
    for cmd in ["q code a", "t show a", "do q code PATH=1"] {
        assert!(kit_led(cmd, &call), "{cmd}");
    }
    let moved = move_lines_call("A=1 move-lines a.rs 1=b.rs", &call).expect("a move-lines call");
    assert!(moved.problem.contains("not the kit verb"), "{}", moved.problem);
}

#[test]
fn node_takes_only_listed_flags_and_no_loading_option_anywhere() {
    for args in [
        &["--trace-event-categories", "v8", "a.mjs"][..],
        &["--no-such-flag", "a.mjs"][..],
        &["a.mjs", "--import", "x"][..],
    ] {
        assert_eq!(node_script_path(args), "", "{args:?}");
    }
    for args in [
        &["--test", "--trace-event-categories", "v8", "a.test.mjs"][..],
        &["--test", "--no-such-flag", "a.test.mjs"][..],
        &["--test", "a.test.mjs", "--import=x.test.mjs"][..],
        &["a.test.mjs", "--require", "x"][..],
    ] {
        assert_eq!(node_test_files(args), None, "{args:?}");
    }
    assert_eq!(node_script_path(&["--no-warnings", "a.mjs", "--root", "."]), "a.mjs");
    assert!(node_test_files(&["--test", "--test-concurrency=4", "--test-name-pattern", "x", "a.test.mjs"]).is_some());
    assert!(node_test_files(&["a.test.mjs", "--verbose"]).is_some());
}

fn environment_problem(raw: &str) -> String {
    let env = Env::from_pairs([("HOME", "/h"), ("PATH", "/bin")]);
    let git = raw_git_call("git status").expect("a git call");
    git_call_problem(&git, &GitLine { lead: &[], raw, shell: "bash", blind: false, env: &env })
}

#[test]
fn empty_words_redirects_and_bundles_hide_no_name() {
    for raw in [
        "read -p \"\" PATH; git status",
        "read < f PATH; git status",
        "read 2>/dev/null -r HOME; git status",
        "read -rp '' PATH; git status",
        "read -a PATH; git status",
        "read -Z x PATH; git status",
        "mapfile -t PATH < f; git status",
        "mapfile -C cb -c 1 PATH; git status",
        "PATH=x > log; git status",
        "PATH=x 2>&1; git status",
        "unset -v \"\" HOME; git status",
    ] {
        assert!(!environment_problem(raw).is_empty(), "{raw}");
    }
    for raw in [
        "read -p \"\" answer; git status",
        "read -r line < f; git status",
        "read -u 3 -t 1 line; git status",
        "mapfile -t lines < f; git status",
        "n=x > log; git status",
        "echo PATH > log; git status",
    ] {
        assert_eq!(environment_problem(raw), "", "{raw}");
    }
}
