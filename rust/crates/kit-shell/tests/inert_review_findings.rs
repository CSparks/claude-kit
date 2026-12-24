//! For each place share 2 reads more strictly than the JavaScript after review: what got through, and harmless text of
//! the same shape that still passes. The command strings are data and are never run.

use std::fs;
use std::path::Path;

use kit_base::Env;
use kit_shell::inert::git_call_policy::{git_call_problem, GitLine};
use kit_shell::inert::git_run_commands::{git_run_commands, raw_git_call};
use kit_shell::inert::inert_spans::inert_spans;
use kit_shell::inert::kit_led::{kit_led, KitCall};
use kit_shell::inert::move_lines_call::move_lines_call;
use kit_shell::inert::node_args::{node_loaded_modules, node_test_files};
use kit_store::turn_state::TurnStore;

fn run(cmd: &str) -> (Vec<String>, String) {
    let git = raw_git_call(cmd).unwrap_or_else(|| panic!("a git call: {cmd}"));
    let found = git_run_commands(&git, false);
    (found.texts, found.problem)
}

#[test]
fn a_git_option_or_address_that_names_a_program_is_refused() {
    for (cmd, program) in [
        ("git grep -O'rm a.rs' x", "rm a.rs"),
        ("git grep -nOvim x", "vim"),
        ("git grep --open-files-in-pager=vim x", "vim"),
        ("git fetch --upload-pack='rm a.rs' origin", "rm a.rs"),
        ("git clone -u 'rm a.rs' a b", "rm a.rs"),
        ("git ls-remote --exec='rm a.rs' origin", "rm a.rs"),
        ("git push --receive-pack 'rm a.rs' origin main", "rm a.rs"),
        ("git push --exec='rm a.rs' origin", "rm a.rs"),
        ("git archive --remote=x --exec='rm a.rs' HEAD", "rm a.rs"),
        ("git clone 'ext::sh -c ls' b", "sh -c ls"),
        ("git remote add x 'ext::rm a.rs'", "rm a.rs"),
    ] {
        let (texts, problem) = run(cmd);
        assert!(texts.iter().any(|t| t == program), "{cmd}: {texts:?}");
        assert!(!problem.is_empty(), "{cmd}");
    }
    assert!(!run("git grep -O x").1.is_empty());
    for cmd in [
        "git grep -n upload-pack",
        "git grep -eTODO_O src",
        "git push -u origin main",
        "git push --follow-tags origin",
        "git fetch --update-head-ok origin",
        "git ls-remote --exit-code origin",
        "git commit -m 'ext:: addresses are refused'",
        "git clone https://example.invalid/a.git b",
    ] {
        let (texts, problem) = run(cmd);
        assert!(texts.is_empty() && problem.is_empty(), "{cmd}: {texts:?} {problem}");
    }
}

fn environment_problem(raw: &str) -> String {
    let env = Env::from_pairs([("HOME", "/h"), ("PATH", "/bin"), ("GIT_DIR", "x")]);
    let git = raw_git_call("git status").expect("a git call");
    git_call_problem(&git, &GitLine { lead: &[], raw, shell: "bash", blind: false, env: &env })
}

#[test]
fn every_way_of_changing_an_environment_name_is_read() {
    for raw in [
        "PATH=\"a b\"; git status",
        "PATH+=:/x; git status",
        "read PATH < f; git status",
        "read -r -p 'a b' HOME; git status",
        "unset HOME; git status",
        "printf -v GIT_DIR %s x; git status",
        "printf -vPATH %s x; git status",
        "printf -v \"$n\" %s x; git status",
        "for HOME in a; do git status; done",
    ] {
        assert!(!environment_problem(raw).is_empty(), "{raw}");
    }
    for raw in [
        "git status",
        "n=\"a b\"; git status",
        "n+=x; git status",
        "while read -r f; do git status; done < list",
        "unset n; git status",
        "printf -v n %s x; git status",
        "printf '%s' PATH; git status",
        "for f in a b; do git status; done",
    ] {
        assert_eq!(environment_problem(raw), "", "{raw}");
    }
}

#[test]
fn inline_code_is_inert_only_when_the_grammar_proves_it() {
    for cmd in [
        r#"python -c "__import__('o' + 's')" "a<b""#,
        r#"node -e "this['constr' + 'uctor']" "a<b""#,
        r#"node --eval="globalThis.x" "a<b""#,
    ] {
        assert!(inert_spans(cmd, "bash").is_empty(), "{cmd}");
    }
    for cmd in [r#"python -c "print('a<b')""#, r#"node -e "console.log('a<b')""#, r#"node --eval="1" "a<b""#] {
        assert!(!inert_spans(cmd, "bash").is_empty(), "{cmd}");
    }
}

#[test]
fn only_the_kits_own_move_lines_is_the_verb_and_an_unresolved_script_is_no_kit_script() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("review-kit-verbs");
    let _ = fs::remove_dir_all(&base);
    for file in ["kit/scripts/move-lines.mjs", "other/scripts/move-lines.mjs", "other/scripts/move-lines/plan.mjs", "runtime/abc1234/scripts/q.mjs"] {
        let path = base.join(file);
        fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        fs::write(path, "// fixture\n").expect("a file");
    }
    let cwd = base.to_string_lossy().into_owned();
    let kit_root = base.join("kit").to_string_lossy().into_owned();
    let runtime = base.join("runtime").to_string_lossy().into_owned();
    let env = Env::from_pairs([("CLAUDE_KIT_RUNTIME", runtime.as_str()), ("HOME", cwd.as_str())]);
    let turns = TurnStore { dir: cwd.clone(), uid: None, dry_run: true };
    let call = KitCall { cwd: &cwd, kit_root: &kit_root, env: &env, turns: &turns };
    let problem = |command: &str| move_lines_call(command, &call).expect("a move-lines call").problem;

    for command in [
        "node other/scripts/move-lines.mjs a.rs 1=b.rs",
        "PATH=./x move-lines a.rs 1=b.rs",
        "NODE_OPTIONS=--require=./x.js node kit/scripts/move-lines.mjs a.rs 1=b.rs",
    ] {
        assert!(problem(command).contains("not the kit verb"), "{command}");
    }
    for command in ["node kit/scripts/move-lines.mjs a.rs 1=b.rs", "move-lines a.rs 1=b.rs"] {
        assert!(!problem(command).contains("not the kit verb"), "{command}");
    }

    assert!(!kit_led("node \"$SCRIPT\" code x", &call));
    assert!(!kit_led("node ${SCRIPT} code x", &call));
    assert!(kit_led("node \"$HOME/runtime/abc1234/scripts/q.mjs\" code x", &call));
    assert!(kit_led("q code x", &call));
}

#[test]
fn a_module_option_after_a_valued_option_and_a_report_file_are_read() {
    for args in [
        &["--max-old-space-size", "4096", "--require", "./x.js", "a.mjs"][..],
        &["--test", "--test-name-pattern", "p", "--import", "pkg", "a.test.mjs"][..],
    ] {
        assert_eq!(node_loaded_modules(args).len(), 1, "{args:?}");
    }
    assert!(node_loaded_modules(&["--trace-warnings", "a.mjs", "-r", "x"]).is_empty());
    for args in [
        &["--test", "--test-reporter=spec", "--test-reporter-destination=src/a.mjs", "a.test.mjs"][..],
        &["--test", "--test_reporter_destination", "out.log", "a.test.mjs"][..],
    ] {
        assert_eq!(node_test_files(args), None, "{args:?}");
    }
    assert!(node_test_files(&["--test", "--test-reporter-destination=stdout", "a.test.mjs"]).is_some());
    assert!(node_test_files(&["--test", "--test-name-pattern", "p", "a.test.mjs"]).is_some());
}
