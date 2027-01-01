//! What the shared reading says of commands deeper than it reads. The command strings are data and are never run.

use kit_base::Env;
use kit_shell::deeper_commands::{inner_runs, runs_deeper, Deeper, Named};
use kit_shell::hits::git_calls::{commit_calls, first_git_call, git_calls};
use kit_shell::lead_command_walk::MAX_NESTING;

const PUSH: &[Named] = &[("git", &["push"])];

fn inside(command: &str, deep: usize) -> String {
    (0..deep).fold(command.to_string(), |inner, _| format!("echo $({inner})"))
}

#[test]
fn a_call_is_hidden_only_below_the_last_level_read() {
    for deep in 0..=MAX_NESTING {
        assert!(!runs_deeper(&inside("git push", deep), "bash", PUSH), "{deep}");
    }
    for deep in [MAX_NESTING + 1, MAX_NESTING + 2, 200] {
        for call in ["git push", "GIT.exe -C a push o", "/usr/bin/git push", "g\"\"it pu''sh", "git -c x=git push"] {
            assert!(runs_deeper(&inside(call, deep), "bash", PUSH), "{deep} {call}");
        }
        // An operator cuts an unquoted nest at the top, so the call behind it is read there.
        assert!(!runs_deeper(&inside("ls; git push", deep), "bash", PUSH), "{deep}");
        for harmless in ["git status", "push git", "digit push", "git log --grep=pushed"] {
            assert!(!runs_deeper(&inside(harmless, deep), "bash", PUSH), "{deep} {harmless}");
        }
        assert!(!runs_deeper(&format!("git push {}", inside("date", deep)), "bash", PUSH), "a call at the top hides nothing");
        let quoted = (0..deep.min(MAX_NESTING + 2)).fold("git push".to_string(), |inner, _| format!("echo \"$({inner})\""));
        assert!(runs_deeper(&quoted, "bash", PUSH), "{quoted}");
    }
}

#[test]
fn the_last_level_hands_back_what_it_does_not_read() {
    let above = inner_runs("echo $(git push)", "bash", MAX_NESTING - 1);
    assert_eq!((above.runs.len(), above.deeper), (1, Deeper::default()));
    let last = inner_runs("echo $(git push)", "bash", MAX_NESTING);
    assert!(last.runs.is_empty() && last.deeper.texts() == ["git push"], "{:?}", last.deeper);
    assert_eq!(last.deeper.commands(&|name| name == "git")[0], ["git", "push"]);
}

#[test]
fn git_calls_say_when_one_stands_deeper() {
    let env = Env::default();
    let deep = format!("{} {}", inside("git commit -m x", MAX_NESTING + 1), inside("git stash", MAX_NESTING + 1));
    let found = git_calls(&deep, "bash", "/r", &env);
    assert!(found.calls.is_empty() && found.may_run("commit") && found.may_run("stash") && !found.may_run("push"));
    assert!(commit_calls(&deep, "bash", "/r", &env)[0].unparsed);
    assert!(first_git_call(&deep, &["add", "stash"], "bash", "/r", &env).is_some_and(|call| call.unparsed && call.sub == "stash"));
    let both = format!("git commit -m \"$({})\"", inside("date", MAX_NESTING + 1));
    let calls = commit_calls(&both, "bash", "/r", &env);
    assert!(calls.len() == 1 && !calls[0].unparsed, "{calls:?}");
}
