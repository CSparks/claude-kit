//! `kit <command> …` is judged as `<command> …` by every check the service runs on a shell call, and by the Stop checks
//! that read the turn's commands. Each form is judged in a fresh project; commands are data and are never run.

mod shell_project;

use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use hook_core::{Answer, Check, Event};
use hook_service::hooks::ported;
use regex::Regex;
use serde_json::json;
use shell_project::{judge, shell_checks, Project, AGENT, BASH, KIT_ROOT, POWERSHELL};

/// A command of each kind some check knows by its name.
const COMMANDS: &[&str] = &[
    "claims --release a9f --reason gone",
    "claims --done src/a.rs",
    "claims --done src/a.rs && ls",
    "t status KIT-T1 done --human",
    "t decide --file d.md",
    "t new bug x",
    "cap bug x",
    "gate-strictness mark one-file-search stopped x",
    "asked",
    "publish",
    "builds --run 'cargo test -p a' --out target/a.txt",
    "builds --run 'cargo check -p a' --out target/a.txt",
    "builds --run 'cat src/a.rs' --out target/a.txt",
    "builds --result run-1",
    "builds --result run-1; builds --result run-1",
    "q code x",
    "q code x --dir src/a.rs",
    "q code x | tail -5",
    "q fts x > src/a.rs",
    "cat src/a.rs | t notes KIT-T1",
];

/// Random names and the text that differs between two projects.
static VARIES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9a-f]{32}|kit-kitform-\d+-\d+").expect("a fixed pattern"));

fn told(answer: &Answer) -> String {
    VARIES.replace_all(&format!("{answer:?}"), "<varies>").into_owned()
}

/// What an answer puts in front of `command`, the command of its call.
fn put_before(answer: &Answer, command: &str) -> Option<String> {
    let changed = answer.changed_input.as_ref()?["command"].as_str().expect("a command");
    let before = changed.strip_suffix(command).unwrap_or_else(|| panic!("{command} was altered: {changed}"));
    Some(VARIES.replace_all(before, "<varies>").into_owned())
}

/// What some check refuses in both forms, and what it refuses in the kit's form alone.
#[derive(Default)]
struct Refused {
    both: BTreeSet<String>,
    kit_only: BTreeSet<String>,
}

/// The forms some check of `event` refuses, each check judged beside the others.
fn all_judged(event: Event, agents: &[&str]) -> Refused {
    // The checks of one event at a time: git does not see a project just written when too many start at once.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    thread::scope(|scope| {
        let runs: Vec<_> = shell_checks(event)
            .into_iter()
            .map(|check| {
                scope.spawn(move || {
                    let started = Instant::now();
                    let mut refused = Refused::default();
                    agents.iter().for_each(|agent| judge_forms(check, event, agent, &mut refused));
                    println!("{} {:.1} s", check.name(), started.elapsed().as_secs_f64());
                    refused
                })
            })
            .collect();
        let mut all = Refused::default();
        for run in runs {
            let one = run.join().expect("no form of the kit's gets by");
            all.both.extend(one.both);
            all.kit_only.extend(one.kit_only);
        }
        all
    })
}

/// The kit's form is refused wherever the plain one is, and changed as it is.
fn judge_forms(check: &dyn Check, event: Event, agent: &str, refused: &mut Refused) {
    for command in COMMANDS {
        for (tool, longer) in [(BASH, format!("kit {command}")), (POWERSHELL, format!("& '{KIT_ROOT}/bin/kit.exe' {command}"))] {
            // `& name` is how PowerShell calls a name that is a text.
            let plain = if tool == POWERSHELL { format!("& {command}") } else { command.to_string() };
            let (short, long) = (judge(check, event, tool, agent, &plain), judge(check, event, tool, agent, &longer));
            let named = format!("{}: {command}", check.name());
            assert!(long.is_refusal() || !short.is_refusal(), "{named} on {tool} `{longer}`, agent `{agent}`");
            if !long.is_refusal() {
                assert_eq!(put_before(&short, &plain), put_before(&long, &longer), "{named} on {tool}, agent `{agent}`");
            }
            if long.is_refusal() {
                let list = if short.is_refusal() { &mut refused.both } else { &mut refused.kit_only };
                list.insert(named);
            }
        }
    }
}

#[test]
fn every_check_before_a_shell_call_refuses_the_kits_form_where_it_refuses_the_plain_one() {
    let Refused { both: refused, kit_only } = all_judged(Event::PreToolUse, &["", AGENT]);
    println!("{refused:#?}");
    // A call that must stand alone is not alone behind the kit's program.
    assert_eq!(kit_only.into_iter().collect::<Vec<_>>(), ["claims-release-gate: claims --done src/a.rs"]);
    for expected in [
        "claims-release-gate: claims --release a9f --reason gone",
        "claims-release-gate: claims --done src/a.rs && ls",
        "build-wrap: builds --run 'cargo test -p a' --out target/a.txt",
    ] {
        assert!(refused.contains(expected), "{expected} is not refused");
    }
}

#[test]
fn every_check_after_a_shell_call_refuses_the_kits_form_where_it_refuses_the_plain_one() {
    assert_eq!(all_judged(Event::PostToolUse, &[AGENT]).kit_only, BTreeSet::new());
}

/// What some check refuses before a call, one of each kind.
const REFUSED: &[&str] = &[
    "git reset --hard",
    "git clean -fdx",
    "git checkout -b other",
    "git worktree add ../w",
    "git push --force",
    "git commit -am x",
    "rm -rf src",
    "claims --release a9f",
    "cargo test -p a",
    "builds --run 'cargo test -p a' --out target/a.txt",
    "grep -rn main src",
    "tail -n 3 src/a.rs",
    "sed -i s/a/b/ src/a.rs",
    "echo x > src/a.rs",
    "node hooks/a.mjs",
    "sleep 60",
];
/// A command (`CMD`) run by a word, an option or a value of the kit's program.
const HOLDERS: &[(&str, &str)] = &[
    (BASH, "\"$(CMD)/claude-kit/bin/kit\" t x"),
    (BASH, "$(CMD)/kit t x"),
    (BASH, "`CMD`/kit t x"),
    (BASH, "\"$(echo \"$(CMD)\")/kit\" t x"),
    (BASH, "kit-build --kit \"$(CMD)\" cargo check"),
    (BASH, "kit-build --kit `CMD` --shim cargo check"),
    (BASH, "kit-build --kit <(CMD) cargo check"),
    (BASH, "kit-build --kit >(CMD) cargo check"),
    (BASH, "kit t notes KIT-T1 \"$(CMD)\""),
    (BASH, "kit t notes KIT-T1 `CMD`"),
    (BASH, "kit t notes KIT-T1 <(CMD)"),
    (BASH, "kit t notes KIT-T1 >(CMD)"),
    (BASH, "kit t x; CMD"),
    (BASH, "CMD && kit t x"),
    (BASH, "\"${X}/kit\" t x \\\n  && CMD"),
    (BASH, "\"${X}/kit\" t notes KIT-T1 \"a\nb\" && CMD"),
    (BASH, "\"$(pwd)/kit\" t x \\\n  && CMD"),
    (BASH, "\"$(pwd)/kit\" t notes KIT-T1 \"a\nb\" && CMD"),
    (BASH, "sudo -u x kit t x \\\n  && CMD"),
    (BASH, "sudo -u x kit t notes KIT-T1 \"a\nb\" && CMD"),
    (BASH, "sudo -u x kit \\\n CMD"),
    (BASH, "\"${X}/kit\" \\\n CMD"),
    (POWERSHELL, "& \"$(CMD)/kit.exe\" t x"),
    (POWERSHELL, "& kit-build --kit $(CMD) cargo check"),
    (POWERSHELL, "kit t notes KIT-T1 \"$(CMD)\""),
    (POWERSHELL, "kit t x; CMD"),
];

/// A command put inside a call of the kit's program is refused as inside a call of any other program.
#[test]
fn nothing_hides_behind_the_kits_program() {
    let failures: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = shell_checks(Event::PreToolUse)
            .into_iter()
            .map(|check| {
                scope.spawn(move || {
                    let mut hidden = Vec::new();
                    let mut met = 0;
                    for command in REFUSED {
                        for (tool, holder) in HOLDERS {
                            let held = holder.replace("CMD", command);
                            let other = held.replace("claude-kit/bin/kit", "x/bin/tool").replace("kit-build", "tool").replace("kit", "tool");
                            if judge(check, Event::PreToolUse, tool, AGENT, &other).is_refusal() {
                                met += 1;
                                if !judge(check, Event::PreToolUse, tool, AGENT, &held).is_refusal() {
                                    hidden.push(format!("{} on {tool}: {held}", check.name()));
                                }
                            }
                        }
                    }
                    println!("{}: {met} refused", check.name());
                    hidden
                })
            })
            .collect();
        runs.into_iter().flat_map(|run| run.join().expect("every command is judged")).collect()
    });
    assert_eq!(failures, Vec::<String>::new());
}

/// A subagent may not release another agent's claims, and lets go of its own files in a call of nothing else.
#[test]
fn the_claims_check_sees_the_command_however_the_kit_is_called() {
    let check = ported().into_iter().find(|check| check.name() == "claims-release-gate").expect("a ported check");
    let kits = ["kit", "kit.exe", "C:/k/kit.exe", "'C:\\a b\\kit.exe'", "\"$HOME/.claude/claude-kit-runtime/current/bin/kit.exe\"", "A=1 kit", "sudo -n kit", "cd x && kit"];
    let written = kits.iter().map(|kit| format!("{kit} claims --release a9f --reason x"));
    let nested = ["cmd /c", "cmd /c \"", "bash -c \"", "powershell -Command \"& ", "kit builds --run \"", "echo \"$(", "K=./kit; $K", "echo x | xargs -n 1"];
    let nested = nested.iter().map(|before| {
        let kit = if before.contains("$K") { "" } else { "kit " };
        let close = if before.ends_with("$(") { ")\"" } else if before.contains('"') { "\"" } else { "" };
        format!("{before} {kit}claims --release a9f --reason x{close}")
    });
    for command in written.chain(nested) {
        for command in [command.clone(), command.replace("--release a9f --reason x", "--done src/a.rs; ls")] {
            for tool in [BASH, POWERSHELL] {
                assert!(judge(check, Event::PreToolUse, tool, AGENT, &command).is_refusal(), "{tool}: {command}");
            }
        }
    }
    for command in ["claims --done src/a.rs", "git commit -m 'kit claims --release'"] {
        assert!(!judge(check, Event::PreToolUse, BASH, AGENT, command).is_refusal(), "{command}");
    }
    // A note that quotes the release is told to word it differently (KIT-T2690).
    assert!(judge(check, Event::PreToolUse, BASH, AGENT, "kit t notes KIT-T1 'kit claims --release is refused'").is_refusal());
}

#[test]
fn a_stop_check_reads_both_forms_of_the_turn_s_commands_alike() {
    let stop = |check: &dyn Check, command: &str, said: &str| {
        let project = Project::new();
        let rows = [
            json!({ "type": "user", "timestamp": "2026-01-02T03:00:00Z", "message": { "role": "user", "content": "please add a new button to the page" } }),
            json!({ "type": "assistant", "timestamp": "2026-01-02T03:01:00Z", "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": "u1", "name": "Bash", "input": { "command": command } }] } }),
            json!({ "type": "user", "timestamp": "2026-01-02T03:01:01Z", "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": "u1", "content": "ok" }] } }),
            json!({ "type": "assistant", "timestamp": "2026-01-02T03:02:00Z", "message": { "role": "assistant", "content": [{ "type": "text", "text": said }] } }),
        ];
        project.0.write("home/projects/p/s1.jsonl", &rows.map(|row| row.to_string()).join("\n"));
        project.call("repo", json!({ "hook_event_name": "Stop", "last_assistant_message": said })).run(check).expect("judged")
    };
    let of = |name: &str| ported().into_iter().find(|check| check.name() == name).expect("a ported check");
    let mut refused = Vec::new();
    for check in ["process-failure-dispatch", "red-test-dispatch"].map(of) {
        for command in ["cap bug 'PROCESS FAILURE: the reader test fails'", "t new feature 'a button'", "ls"] {
            let (short, long) = (stop(check, command, "Noted."), stop(check, &format!("kit {command}"), "Noted."));
            // The text quotes the command as it was sent.
            assert_eq!(told(&short), told(&long).replace(&format!("kit {command}"), command), "{} on `kit {command}`", check.name());
            if short.is_refusal() {
                refused.push(format!("{}: {command}", check.name()));
            }
        }
    }
    assert_eq!(
        refused,
        [
            "process-failure-dispatch: cap bug 'PROCESS FAILURE: the reader test fails'",
            "red-test-dispatch: cap bug 'PROCESS FAILURE: the reader test fails'",
        ]
    );
    // What excuses a turn is read as it was sent, so the second reading excuses nothing.
    let asked = |command: &str| told(&stop(of("request-gate"), command, "Noted."));
    assert_eq!(asked("kit t new feature 'a button'"), asked("ls"));
    assert_ne!(asked("t new feature 'a button'"), asked("ls"));
}
