//! No check before a shell call lets a command through because it stands deeper than the check reads: what is refused
//! inside one other command is refused inside any number. Commands are data and are never run.

mod shell_project;

use std::thread;

use hook_core::Event;
use kit_shell::lead_command_walk::MAX_NESTING;
use shell_project::{judge, judge_in, refuses_as_written, shell_checks, AGENT, BASH};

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

/// The longest plain word of `command` split by a line continuation, the command as it stands where it has none.
fn split_over_lines(command: &str) -> String {
    let plain = |word: &&str| word.len() > 2 && word.bytes().all(|b| b.is_ascii_alphabetic());
    let Some(word) = command.split_whitespace().filter(plain).max_by_key(|word| word.len()) else { return command.to_string() };
    let (head, tail) = word.split_at(word.len() / 2);
    command.replacen(word, &format!("{head}\\\n{tail}"), 1)
}

/// A line whose quoting the lexer calls doubtful, though it runs.
const DOUBTED: &str = "echo \"$(echo \"$(echo \"$(date)\")\")\"";

/// What a check refuses on a line of its own it refuses split over two lines, and below a comment, which no backslash
/// carries into the next line. Each again beside a line of doubtful quoting.
#[test]
fn a_command_is_refused_however_its_lines_are_cut() {
    let passed: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = shell_checks(Event::PreToolUse)
            .into_iter()
            .map(|check| {
                scope.spawn(move || {
                    let refuses = |line: &str| judge(check, Event::PreToolUse, BASH, AGENT, line).is_refusal();
                    let mut passed = Vec::new();
                    for command in REFUSED.iter().filter(|command| refuses(command)) {
                        let split = split_over_lines(command);
                        let cut = [command.to_string(), split.clone(), format!("# x \\\n{command}"), format!("# x\\\n{command}"), format!("# x \\\n{split}"), format!("# x\\\n{split}")];
                        let inside = |line: &String| format!("bash -c '{line}'");
                        let inner = cut.iter().filter(|line| !line.contains('\'') && refuses(&inside(&command.to_string()))).map(inside);
                        let lines = cut.iter().cloned().chain(inner).flat_map(|line| [line.clone(), format!("{line}\n{DOUBTED}"), format!("{DOUBTED}\n{line}")]);
                        passed.extend(lines.filter(|line| !refuses(line)).map(|line| format!("{}: {line}", check.name())));
                    }
                    if refuses("git push") {
                        let in_quotes = format!("{DOUBTED}\n# x \\\ngit -c a=\" #b\" \\\npush");
                        passed.extend((!refuses(&in_quotes)).then(|| format!("{}: {in_quotes}", check.name())));
                    }
                    passed
                })
            })
            .collect();
        runs.into_iter().flat_map(|run| run.join().expect("every command is judged")).collect()
    });
    assert!(passed.is_empty(), "passed: {passed:#?}");
}

/// What passes on one line is not refused over several for the lines being joined, in each word and between the words. A
/// check may still take a command in one plain form only.
#[test]
fn a_command_that_passes_passes_however_its_lines_are_cut() {
    const PASSING: &[&str] = &[
        "git status", "git add src/a.rs", "git log -1 --format=%h", "ls src", "node scripts/broker/wait.mjs j-1 --timeout 100",
        "node scripts/broker/submit.mjs --kind test", "builds --run 'ls src' --out target/a.txt", "q code main --path src", "cat src/a.rs",
        "cp a.txt target/a.txt", "sleep 1", "cargo check -p a", "claims --list", "echo '# x' && date",
    ];
    let refused: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = shell_checks(Event::PreToolUse)
            .into_iter()
            .map(|check| {
                scope.spawn(move || {
                    let refuses = |line: &str| judge(check, Event::PreToolUse, BASH, AGENT, line).is_refusal();
                    let passing = REFUSED.iter().chain(PASSING).filter(|command| !refuses(command));
                    let cut = passing.flat_map(|command| [split_over_lines(command), command.replace(' ', " \\\n  "), format!("# x \\\n{command}")]);
                    let only_joined = |line: &String| refuses(line) && !refuses_as_written(check, Event::PreToolUse, AGENT, line);
                    cut.filter(only_joined).map(|line| format!("{}: {line}", check.name())).collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter().flat_map(|run| run.join().expect("every command is judged")).collect()
    });
    assert!(refused.is_empty(), "refused: {refused:#?}");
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
            deep(&format!("env -iC ../repo git {call}")),
            deep(&format!("env --chd ../repo git {call}")),
            deep(&format!("sudo -D ../repo git {call}")),
            deep(&format!("git -c core.worktree=../repo {call}")),
            format!("cd ../repo && {}", deep(&format!("git {call}"))),
        ] {
            assert!(refuses(&away), "{name}: {away}");
        }
        assert!(!refuses(&deep(&format!("git {call}"))), "{name}");
    }
}

/// A line of doubtful quoting is as little known as a deep one: from a repo without the kit it is refused where it names
/// another folder.
#[test]
fn a_doubted_branch_is_refused_from_outside_when_the_line_names_another_folder() {
    let check = shell_checks(Event::PreToolUse).into_iter().find(|check| check.name() == "branch-guard").expect("the check runs before a shell call");
    let refuses = |line: &str| judge_in("plain", check, Event::PreToolUse, BASH, AGENT, line).is_refusal();
    for away in ["cd ../repo && git checkout -b other", "git -C ../repo checkout -b other", "env --chdir=../repo git checkout -b other"] {
        assert!(refuses(&format!("{DOUBTED}; {away}")), "{away}");
        assert!(refuses(&format!("{away}; echo 'open")), "{away}");
    }
    assert!(!refuses(&format!("{DOUBTED}; git checkout -b other")));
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
