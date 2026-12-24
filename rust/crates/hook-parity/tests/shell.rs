//! The ready shell cases against the JavaScript, and the transcript reader against a transcript written here.

use std::panic::AssertUnwindSafe;

use hook_core::{Answer, Call, Check, Verdict};
use hook_parity::{
    check_cases, check_shell_hook, check_transcripts, ready_cases, seeded_pair, tool_call, transcript_cases, transcripts_root,
    Side,
};
use kit_base::Env;
use serde_json::json;

/// A port that lets every call through.
struct PassesAll;

impl Check for PassesAll {
    fn name(&self) -> &'static str {
        "python-stdin-gate"
    }
    fn check_id(&self) -> &'static str {
        "python-stdin-gate"
    }
    fn run(&self, _call: &Call) -> Verdict {
        Ok(Answer::pass())
    }
}

#[test]
fn every_refused_case_is_refused_by_its_hook_in_the_seeded_repo() {
    let cases = ready_cases();
    let pair = seeded_pair();
    let side = &pair.sides[0];
    let refused: Vec<_> = cases.iter().enumerate().filter_map(|(i, c)| Some((i, c, c.refused_by.as_ref()?))).collect();
    assert!(!refused.is_empty() && refused.len() < cases.len(), "both kinds of call are read");
    let wrong: Vec<_> = refused
        .into_iter()
        .filter(|(i, case, script)| side.run_js(script, &case.payload(i + 1, "PreToolUse", side)).status != 2)
        .map(|(_, case, script)| format!("{}: {script}", case.name))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

/// The message a check of `hook-parity` panics with.
fn panic_of(run: impl FnOnce()) -> String {
    let panicked = std::panic::catch_unwind(AssertUnwindSafe(run)).expect_err("the check fails");
    panicked.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn a_port_that_answers_wrong_fails_exactly_its_cases() {
    let told = panic_of(|| check_shell_hook(&PassesAll));
    assert!(told.starts_with("1 failing case(s):\nPreToolUse: a python that would hang"), "{told}");
}

#[test]
fn a_ports_own_cases_are_each_compared() {
    let shell = |command: &str| tool_call("Bash", json!({ "command": command }));
    let reports = check_cases(&PassesAll, |_| {}, &[shell("git status"), json!({ "hook_event_name": "PreToolUse" })]);
    assert_eq!(reports.len(), 2);
    let told = panic_of(|| {
        check_cases(&PassesAll, |_| {}, &[shell("git status"), shell("python -")]);
    });
    assert!(told.starts_with("1 failing case(s):\n") && told.contains("python -"), "{told}");
}

#[test]
fn transcript_calls_are_compared_until_one_differs() {
    let side = Side::new("tc");
    let root = std::path::PathBuf::from(&side.dir).join("log");
    let calls = |commands: &[&str]| {
        let parts: Vec<_> =
            commands.iter().map(|c| json!({ "type": "tool_use", "name": "Bash", "input": { "command": c } })).collect();
        side.write("log/session.jsonl", &json!({ "cwd": "/work/app", "message": { "content": parts } }).to_string());
    };
    calls(&["echo one", "git status"]);
    assert_eq!(check_transcripts(&PassesAll, &root, 10), 2);
    calls(&["echo one", "python -", "git status"]);
    let told = panic_of(|| {
        check_transcripts(&PassesAll, &root, 10);
    });
    assert!(told.contains("python -") && !told.contains("echo one"), "{told}");
}

#[test]
fn a_transcript_gives_its_shell_calls_and_drops_those_that_leave_the_fixture() {
    let side = Side::new("tr");
    let cwd = if cfg!(windows) { r"Z:\work\app" } else { "/work/app" };
    let use_of = |tool: &str, command: &str| json!({ "type": "tool_use", "name": tool, "input": { "command": command } });
    let line = |sidechain: bool, parts: Vec<serde_json::Value>| {
        json!({ "cwd": cwd, "isSidechain": sidechain, "message": { "content": parts } }).to_string()
    };
    let under = format!("cd {}/src", cwd.replace('\\', "/"));
    let beside = format!("cat {}2/notes", cwd.replace('\\', "/"));
    let ordinary = [
        under.as_str(), "git status", "cargo check -p kit-base -j 4", r#"git commit -m "wip""#, "ls src/lib.rs",
        "git clone https://example.com/owner/repo.git",
    ];
    let leaving = [
        "git -C https://../../../x push", r#"cat ."".//x"#, r#"cat .""./x"#, r"cat .\./x", "cat .''./x", "cat ../x", "cd ..",
        "git -C //host/share push", "git clone //host/share/repo", r#"git -C "//host/share" push"#, r"git -C \/host\share push",
        "git --git-dir=//host/share log", "git --git-dir=/etc log", "git -C//host/share push", "git -C/etc log",
        r"type \\host\share\x", r"type Q:\x", "cat C:/x", "cat /etc/hosts", "cat $ROOT/etc/hosts", "ls ~/notes",
        "git clone file:///srv/repo", "git clone https://host@/x", "scp x host:/srv", "cat </etc/hosts",
        "curl -d @/etc/hosts", "echo a > /dev/null", "echo a && ls", "npm install left-pad", "cargo --quiet add serde",
        "git --git-dir=D:x log", "make -fD:x", "env X=D:x ls", beside.as_str(),
    ];
    let shell = |commands: &[&str]| line(false, commands.iter().map(|command| use_of("Bash", command)).collect());
    let text = [
        shell(&leaving),
        shell(&ordinary),
        line(false, vec![use_of("Read", "not a shell call")]),
        line(true, vec![use_of("PowerShell", "Get-Item ."), use_of("PowerShell", "Get-Item .")]),
        "not json \"tool_use\"".to_string(),
    ]
    .join("\n");
    side.write("log/one/session.jsonl", &text);
    let root = std::path::PathBuf::from(&side.dir).join("log");
    let found: Vec<(String, String, bool)> =
        transcript_cases(&root, 100).into_iter().map(|c| (c.tool, c.command, c.agent)).collect();
    let call = |tool: &str, command: &str, agent| (tool.to_string(), command.to_string(), agent);
    let mut expected: Vec<_> = ordinary.iter().map(|command| call("Bash", command, false)).collect();
    expected[0] = call("Bash", "cd ./src", false);
    expected.push(call("PowerShell", "Get-Item .", true));
    assert_eq!(found, expected);
    assert_eq!(transcript_cases(&root, 1).len(), 1);
}

/// Reads this machine's transcripts and prints only how many calls it found.
#[test]
#[ignore = "reads this machine's session transcripts"]
fn this_machines_transcripts_give_cases() {
    let found = transcript_cases(&transcripts_root(&Env::from_process()), 50);
    println!("{} call(s) found", found.len());
    assert!(!found.is_empty());
}
