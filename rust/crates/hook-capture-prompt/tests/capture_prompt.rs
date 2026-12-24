//! What the hook keeps, and the comparison with the JavaScript. The JavaScript hook has no test file of its own.

use hook_capture_prompt::CHECK;
use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{Answer, Check};
use hook_parity::{Pair, Side};
use serde_json::{json, Value};

fn prompt(text: Value) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "prompt": text })
}

/// The files the turn state holds after one prompt in a folder with `marker`.
fn kept(marker: &str, text: Value) -> Vec<String> {
    let repo = TempDir::new("capture-repo");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    if !marker.is_empty() {
        repo.write(marker, "key: KIT\n");
    }
    let state = TempDir::new("capture-state");
    let answer = TestCall::new(prompt(text))
        .cwd(&repo.path(""))
        .env("CLAUDE_KIT_TURN_STATE", &state.path(""))
        .run(CHECK)
        .expect("never a fault");
    assert_eq!(answer, Answer::pass());
    std::fs::read_dir(state.path(""))
        .expect("state folder")
        .flatten()
        .map(|entry| std::fs::read_to_string(entry.path()).expect("state file"))
        .collect()
}

#[test]
fn the_prompt_of_an_adopted_repo_is_kept() {
    let expected = format!("{{\"prompt\":\"  add a thing \",\"ts\":{TEST_NOW_MS}}}\n");
    assert_eq!(kept(".ai/config.yml", json!("  add a thing ")), [expected]);
}

#[test]
fn a_prompt_starts_no_program_and_stays_in_its_time() {
    let (repo, state) = (TempDir::new("capture-cost"), TempDir::new("capture-cost-state"));
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "");
    let call = TestCall::new(prompt(json!("add a thing"))).cwd(&repo.path("")).env("CLAUDE_KIT_TURN_STATE", &state.path(""));
    call.assert_within(CHECK, CHECK.budget()).expect("never a fault");
}

#[test]
fn nothing_is_kept_without_a_prompt_or_an_adopted_repo() {
    assert!(kept("", json!("add a thing")).is_empty());
    assert!(kept(".ai/config.yml", json!(" \t\n")).is_empty());
    assert!(kept(".ai/config.yml", json!(7)).is_empty());
}

/// The slot this hook writes, its time blanked.
fn slot(side: &Side) -> Option<String> {
    let entries = std::fs::read_dir(format!("{}/state", side.dir)).expect("state folder").flatten();
    let file = entries.map(|entry| entry.path()).find(|path| path.to_string_lossy().ends_with(".request-capture.json"))?;
    let text = std::fs::read_to_string(file).expect("slot");
    Some(text.split(",\"ts\":").next().unwrap_or("").to_string())
}

// The launcher also prints other hooks' notices after this one, so what is compared is the status and the slot written.
#[test]
fn it_keeps_what_the_javascript_keeps() {
    let cases = [
        prompt(json!("please add \"a\" thing\n\u{2028}ü ")),
        prompt(json!("")),
        prompt(json!("   ")),
        prompt(json!(12)),
        json!({ "hook_event_name": "UserPromptSubmit" }),
    ];
    for (at, (case, adopted)) in cases.iter().map(|case| (case, true)).chain([(&cases[0], false)]).enumerate() {
        let pair = Pair::new(|side: &Side| {
            side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
            if !adopted {
                std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted");
            }
        });
        let report = pair.compare(CHECK, |_| case.clone());
        assert_eq!((report.javascript.status, report.rust.status), (0, 0), "{report:#?}");
        assert!(report.rust.stdout.is_empty(), "{report:#?}");
        assert_eq!(slot(&pair.sides[0]), slot(&pair.sides[1]), "case {at}");
        assert_eq!(slot(&pair.sides[1]).is_some(), at == 0, "case {at}");
    }
}
