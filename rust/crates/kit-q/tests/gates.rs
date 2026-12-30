//! `q gates … --draft` through this program and through the JavaScript, on real drafts.
//!
//! `KIT_PARITY_DRAFTS` is a folder of drafts, `KIT_PARITY_CWD` the project they were written in, `KIT_PARITY_TRANSCRIPT` a
//! session's transcript, `KIT_PARITY_SKIP` and `KIT_PARITY_TAKE` a part of the drafts. A file with questions is a
//! questionnaire, one with a prompt an Agent call, any other a reply. A questionnaire that passes has its summary kept for
//! an hour, as any dry run does.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/q.mjs");

fn gate_of(file: &Path) -> &'static str {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    match serde_json::from_str::<Value>(&text) {
        Ok(draft) if draft.is_array() || draft.get("questions").is_some() => "question",
        Ok(draft) if draft.get("prompt").is_some() => "agent",
        _ => "reply",
    }
}

/// What a program says of a draft. The triage rule of a live block is no part of it.
fn told(mut command: Command, gate: &str, file: &Path, cwd: &str, transcript: &str) -> (String, String, Option<i32>) {
    command.args(["gates", gate, "--draft"]).arg(file).args(["--transcript", transcript]).current_dir(cwd);
    let out = command.env_remove("CLAUDE_CODE_SESSION_ID").output().expect("the program starts");
    let said = |bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes).into_owned();
        text.lines().filter(|line| !line.starts_with("BLOCK TRIAGE") && !line.trim().is_empty()).map(|line| format!("{}\n", line.trim_end())).collect::<String>()
    };
    (said(&out.stdout), said(&out.stderr), out.status.code())
}

fn first_difference(old: &str, new: &str) -> String {
    let lines = |text: &str| text.lines().map(str::to_string).chain([String::new()]).collect::<Vec<_>>();
    let pairs = lines(old).into_iter().zip(lines(new));
    pairs.into_iter().find(|(a, b)| a != b).map_or_else(String::new, |(a, b)| format!("\n    node {a}\n    rust {b}"))
}

#[test]
#[ignore = "judges drafts of this machine; name KIT_PARITY_DRAFTS, KIT_PARITY_CWD and KIT_PARITY_TRANSCRIPT"]
fn real_drafts_are_judged_the_same() {
    let named = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let count = |name: &str, other: usize| std::env::var(name).map_or(other, |text| text.parse().expect("a count"));
    let (cwd, transcript) = (named("KIT_PARITY_CWD"), named("KIT_PARITY_TRANSCRIPT"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(named("KIT_PARITY_DRAFTS")).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.retain(|file| file.is_file() && !file.to_string_lossy().ends_with(".fixed.json"));
    files.sort();
    let (mut asked, mut codes, mut found) = (0, Vec::new(), Vec::new());
    for file in files.iter().skip(count("KIT_PARITY_SKIP", 0)).take(count("KIT_PARITY_TAKE", usize::MAX)) {
        let gate = gate_of(file);
        let mut node = Command::new("node");
        node.arg(SCRIPT);
        let old = told(node, gate, file, &cwd, &transcript);
        let new = told(Command::new(env!("CARGO_BIN_EXE_kit-q")), gate, file, &cwd, &transcript);
        asked += 1;
        codes.push(format!("{gate} {:?}", new.2));
        if old != new {
            let place = format!("{}{}", first_difference(&old.0, &new.0), first_difference(&old.1, &new.1));
            found.push(format!("{gate} {}: node {:?}, rust {:?}{place}", file.display(), old.2, new.2));
        }
    }
    println!("{asked} drafts judged ({}), {} differ", codes.join(", "), found.len());
    assert!(asked > 0 && found.is_empty(), "{}", found.join("\n"));
}
