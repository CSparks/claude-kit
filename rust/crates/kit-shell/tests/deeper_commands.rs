//! What the shared reading says of commands deeper than it reads. The command strings are data and are never run.

use kit_base::Env;
use kit_shell::continued_lines::readings;
use kit_shell::deeper_commands::{inner_runs, may_act_elsewhere, runs_deeper, unsplit, Deeper, Named};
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

/// A name is read as the other readers read it, and a word split over two lines is whole.
#[test]
fn a_call_is_found_by_any_spelling_of_its_name_and_over_split_lines() {
    const INSTALL: &[Named] = &[("npm", &["install"])];
    for call in ["npm install a", "npm.cmd install a", "NPM.BAT install a", "npm ins\\\ntall a", "n\\\npm install a"] {
        let line = format!("echo \"$({})\"", inside(call, MAX_NESTING + 1));
        assert!(runs_deeper(&line, "bash", INSTALL), "{line}");
    }
    assert!(Deeper::from("npm ins`\r\ntall a").names(INSTALL), "PowerShell");
    assert!(Deeper::from("echo a\\\\\nnpm ins\\\ntall a").names(INSTALL), "an escaped escape ends its line");
    for other in ["npm.txt install", "npm ins\ntall a", "npm ls \\\n install-strategy"] {
        assert!(!runs_deeper(&format!("echo \"$({})\"", inside(other, MAX_NESTING + 1)), "bash", INSTALL), "{other}");
    }
    assert_eq!(unsplit("git pu\\\nsh \"o\"\nls"), "git push o\nls");
}

/// No backslash carries a comment on, and none joins lines inside single quotes.
#[test]
fn a_line_below_a_comment_is_read_on_its_own() {
    assert_eq!(readings("# x \\\ngit pu\\\nsh", "bash"), ["# x \\\ngit push"]);
    assert_eq!(readings("sh -c '# x \\\ngit push'", "bash"), ["sh -c '# x \\\ngit push'"]);
    assert_eq!(readings("echo \"a\\\nb\" 'c' d\\\ne", "bash"), ["echo \"ab\" 'c' de"]);
    let doubted = "echo '# x \\\ngit -c a=\" #b\" \\\npush";
    assert_eq!(readings(doubted, "bash"), [doubted, "echo '# x git -c a=\" #b\" push\ngit -c a=\" #b\" push\npush"]);
    assert!(Deeper::from("# x\\\ngit pu\\\nsh").names(PUSH));
    assert!(unsplit("# x\\\ngit pu\\\nsh").contains("\ngit push"));
}

#[test]
fn a_line_that_names_another_folder_is_told() {
    for away in ["cd /r && ls", "git -C /r add a", "env -C/r ls", "git --git-dir=/r/.git add", "GIT_WORK_TREE=/r git add", "$env:GIT_DIR='r'; git add", "echo $(pus\\\nhd /r)", "env -iC /r ls", "env --ch /r ls", "sudo -D /r ls", "git -c core.worktree=/r add"] {
        assert!(may_act_elsewhere(away), "{away}");
    }
    for here in ["git commit -m x", "echo $(git commit -c HEAD)", "ls abcd"] {
        assert!(!may_act_elsewhere(here), "{here}");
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
