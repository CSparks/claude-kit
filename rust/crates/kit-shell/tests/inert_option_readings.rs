//! Option spellings that hand a program a command or a module (KIT-D217): bundles, attached values and shortenings are
//! read, and harmless text of the same shape still passes. The command strings are data and are never run.

use kit_shell::inert::git_run_commands::{git_run_commands, raw_git_call};
use kit_shell::inert::inert_spans::inert_spans;
use kit_shell::inert::node_args::{node_loaded_modules, node_test_files};

fn run_texts(cmd: &str) -> (Vec<String>, String) {
    let git = raw_git_call(cmd).unwrap_or_else(|| panic!("a git call: {cmd}"));
    let run = git_run_commands(&git, false);
    (run.texts, run.problem)
}

#[test]
fn rebase_exec_is_found_attached_bundled_and_shortened() {
    for cmd in [
        "git rebase -x'rm a.rs' main",
        "git rebase -ix'rm a.rs' main",
        "git rebase --exe 'rm a.rs' main",
        "git rebase --exe='rm a.rs' main",
        "git rebase --ex='rm a.rs' main",
        "git rebase --exec 'rm a.rs' main",
    ] {
        assert_eq!(run_texts(cmd).0, ["rm a.rs"], "{cmd}");
    }
}

#[test]
fn a_rebase_without_exec_runs_nothing() {
    for cmd in ["git rebase main", "git rebase -iv main", "git rebase --empty=drop main", "git rebase --edit-todo"] {
        assert_eq!(run_texts(cmd), (Vec::new(), String::new()), "{cmd}");
    }
}

#[test]
fn a_tool_option_is_refused_in_every_spelling() {
    for cmd in [
        "git difftool -yx vim",
        "git difftool -yt meld",
        "git difftool --extc=vim",
        "git mergetool --too=x",
        "git difftool -x'rm a\nrm b'",
    ] {
        assert!(!run_texts(cmd).1.is_empty(), "{cmd}");
    }
    for cmd in ["git difftool -y -d main", "git difftool --no-prompt", "git difftool --tool-help", "git mergetool -y"] {
        assert!(run_texts(cmd).1.is_empty(), "{cmd}");
    }
}

#[test]
fn an_underscored_loading_option_is_read() {
    assert_eq!(node_loaded_modules(&["--env_file", ".env", "a.mjs"]), [".env"]);
    assert_eq!(node_loaded_modules(&["--experimental_loader=x.mjs", "a.mjs"]), ["x.mjs"]);
    assert_eq!(node_test_files(&["--env_file=.env", "a.test.mjs"]), None);
    assert!(node_loaded_modules(&["--pending_deprecation", "a.mjs"]).is_empty());
}

#[test]
fn a_test_runner_module_option_is_a_loaded_module() {
    for args in [
        ["--test", "--test-reporter=./x.mjs", "a.test.mjs"],
        ["--test", "--test_reporter=./x.mjs", "a.test.mjs"],
        ["--test", "--test-global-setup=x.mjs", "a.test.mjs"],
    ] {
        assert_eq!(node_loaded_modules(&args).len(), 1, "{args:?}");
        assert_eq!(node_test_files(&args), None, "{args:?}");
    }
    for args in [["--test", "--test-reporter=spec", "a.test.mjs"], ["--test", "--test-reporter=tap", "a.test.mjs"]] {
        assert!(node_loaded_modules(&args).is_empty(), "{args:?}");
        assert!(node_test_files(&args).is_some(), "{args:?}");
    }
}

#[test]
fn attached_and_repeated_node_code_that_reaches_a_shell_is_not_inert() {
    for cmd in [
        r#"node --eval="require('child_process')" "a""#,
        r#"node -e "1" -e "require('child_process')""#,
        r#"node -p "1" --eval="require('child_process')""#,
    ] {
        assert!(inert_spans(cmd, "bash").is_empty(), "{cmd}");
    }
    for cmd in [r#"node -e "console.log('a<b')""#, r#"node --eval="1" "a<b""#, r#"node -e "1" -e "2""#] {
        assert_eq!(inert_spans(cmd, "bash").len(), 2, "{cmd}");
    }
}
