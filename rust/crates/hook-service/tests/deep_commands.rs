//! No check before a shell call lets a command through because it stands deeper than the check reads: what is refused
//! inside one other command is refused inside any number. Commands are data and are never run.

mod shell_project;

use std::thread;

use hook_core::Event;
use kit_shell::lead_command_walk::MAX_NESTING;
use shell_project::{judge, judge_in, shell_checks, AGENT, BASH};

/// What some check refuses, one of each kind.
const REFUSED: &[&str] = &[
    "git reset --hard",
    "git clean -fdx",
    "git stash drop",
    "git checkout -b other",
    "git worktree add ../w",
    "git push",
    "git push --force",
    "gh pr create --fill",
    "git commit -am x",
    "git -C \"$X\" commit -m x",
    "git pu\\\nsh",
    "git check\\\nout -b other",
    "git re\\\nset --hard",
    "npm ins\\\ntall left-pad",
    "npm.cmd install left-pad",
    "yarn.bat add left-pad",
    "cargo.exe add serde",
    "rm -rf src",
    "npm install left-pad",
    "cargo add serde",
    "claims --release a9f",
    "claims --done src/a.rs",
    "cargo test -p a",
    "builds --run 'cargo test -p a' --out target/a.txt",
    "builds --result run-1",
    "grep -rn main src",
    "q code x --dir src/a.rs",
    "tail -n 3 src/a.rs",
    "sed -i s/a/b/ src/a.rs",
    "echo x > src/a.rs",
    "cp a.exe target/debug/a.exe",
    "node hooks/pre-write.mjs",
    "hooks/pre-write.mjs",
    "python - < a.py",
    "sleep 60",
    "node scripts/broker/wait.mjs j-1",
];
/// A command (`CMD`) inside another, and what each further level puts round the inner command.
const FORMS: &[(&str, &str)] = &[
    ("echo \"$(CMD)\"", "echo $(CMD)"),
    ("echo \"$(CMD)\"", "echo \"$(CMD)\""),
    ("echo $(CMD)", "echo $(CMD)"),
    ("eval CMD", "eval CMD"),
];
/// Refused below the deepest level read, though the gate opens no command inside another: nothing of such a line is known.
const DEEP_ONLY: &[(&str, &str)] = &[
    ("destructive-gate", "git reset --hard"),
    ("destructive-gate", "git clean -fdx"),
    ("destructive-gate", "git stash drop"),
    ("destructive-gate", "git push --force"),
    ("destructive-gate", "rm -rf src"),
    ("license-guard", "npm install left-pad"),
    ("license-guard", "cargo add serde"),
    ("destructive-gate", "git re\\\nset --hard"),
    ("license-guard", "npm ins\\\ntall left-pad"),
    ("license-guard", "npm.cmd install left-pad"),
    ("license-guard", "yarn.bat add left-pad"),
    ("license-guard", "cargo.exe add serde"),
    ("branch-guard", "git check\\\nout -b other"),
    ("branch-guard", "git checkout -b other"),
    ("branch-guard", "git worktree add ../w"),
];

fn at_depth((outer, each): (&str, &str), depth: usize, command: &str) -> String {
    let inner = (1..depth).fold(command.to_string(), |inner, _| each.replace("CMD", &inner));
    outer.replace("CMD", &inner)
}

#[test]
fn what_is_refused_inside_one_command_is_refused_inside_any_number() {
    let found: Vec<(String, Vec<String>)> = thread::scope(|scope| {
        let runs: Vec<_> = shell_checks(Event::PreToolUse)
            .into_iter()
            .map(|check| {
                scope.spawn(move || {
                    let refuses = |line: &str| judge(check, Event::PreToolUse, BASH, AGENT, line).is_refusal();
                    let (mut met, mut hidden) = (Vec::new(), Vec::new());
                    for command in REFUSED {
                        for form in FORMS {
                            let is_listed = DEEP_ONLY.contains(&(check.name(), command));
                            if !is_listed && !refuses(&at_depth(*form, 1, command)) {
                                continue;
                            }
                            if !met.contains(command) {
                                met.push(command);
                            }
                            let deep = [MAX_NESTING + 1, MAX_NESTING + 2, MAX_NESTING * 3].map(|depth| at_depth(*form, depth, command));
                            hidden.extend(deep.into_iter().filter(|line| !refuses(line)).map(|line| format!("{}: {line}", check.name())));
                        }
                    }
                    (format!("{}: {met:?}", check.name()), hidden)
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().expect("every command is judged")).collect()
    });
    let met: String = found.iter().map(|(met, _)| format!("{met}\n")).collect();
    println!("{met}");
    for (check, command) in [
        ("upstream-gate", "git push"), ("upstream-gate", "gh pr create"), ("claims-release-gate", "hooks/pre-write.mjs"),
        ("commit-gate", "commit -m x"), ("branch-guard", "git checkout"), ("test-exe-in-place-gate", "cp a.exe"),
        ("upstream-gate", r"git pu\\\nsh"),
    ] {
        let line = met.lines().find(|line| line.starts_with(check)).unwrap_or_default();
        assert!(line.contains(command), "{check} refuses no {command}: {line}");
    }
    let hidden: Vec<String> = found.into_iter().flat_map(|(_, hidden)| hidden).collect();
    assert!(hidden.is_empty(), "passed: {hidden:#?}");
}

/// From a repo without the kit a deep commit, stash or checkout is refused where the line names another folder, which may
/// be a project's, and passes where it names none.
#[test]
fn a_deep_git_call_is_refused_from_outside_when_the_line_names_another_folder() {
    for (name, call) in [("commit-gate", "commit -m x"), ("worktree-guard", "stash"), ("branch-guard", "checkout -b other")] {
        let check = shell_checks(Event::PreToolUse).into_iter().find(|check| check.name() == name).expect("the check runs before a shell call");
        let refuses = |line: &str| judge_in("plain", check, Event::PreToolUse, BASH, AGENT, line).is_refusal();
        let deep = |command: &str| at_depth(FORMS[0], MAX_NESTING + 1, command);
        for away in [
            deep(&format!("git -C ../repo {call}")),
            deep(&format!("git --git-dir=../repo/.git {call}")),
            deep(&format!("GIT_DIR=../repo/.git git {call}")),
            deep(&format!("env -C ../repo git {call}")),
            format!("cd ../repo && {}", deep(&format!("git {call}"))),
        ] {
            assert!(refuses(&away), "{name}: {away}");
        }
        assert!(!refuses(&deep(&format!("git {call}"))), "{name}");
    }
}

/// Depth alone refuses nothing.
#[test]
fn a_harmless_command_passes_however_deep_it_stands() {
    for check in shell_checks(Event::PreToolUse) {
        for command in ["date", "git status", "git log -1 --format=%h", "ls src"] {
            for form in FORMS {
                for depth in [1, MAX_NESTING, MAX_NESTING + 1, MAX_NESTING * 3] {
                    let line = at_depth(*form, depth, command);
                    assert!(!judge(check, Event::PreToolUse, BASH, AGENT, &line).is_refusal(), "{}: {line}", check.name());
                }
            }
        }
    }
}
