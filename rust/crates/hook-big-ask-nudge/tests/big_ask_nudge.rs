//! The cases of hooks/big-ask-nudge.test.mjs, and the comparison with the JavaScript. Its malformed-payload case is
//! the core's: a payload that cannot be read reaches no check.

use hook_big_ask_nudge::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_parity::{check_cases, Side};
use serde_json::{json, Value};

const BIG: &str = "Redesign the entire authentication architecture across the whole system and migrate every service to use the new identity provider. This will touch every module and require end-to-end changes throughout the codebase.";
const FROM_SCRATCH: &str = "We need to rewrite the payments module from scratch. The current implementation is too tightly coupled to the legacy billing system and needs a full end-to-end replacement that works with the new provider API.";
const OVERHAUL: &str = "Can you overhaul the permissions system? It needs to support RBAC across every service in the platform, replacing the current flat model with a hierarchical one that handles inheritance and delegation throughout the whole codebase.";
const ROUTINE_LONG: &str = "Please update the documentation for the login screen to explain what the email field and password field do, and add a note about resetting the password. Also make the text a bit clearer and add a sentence about the two-factor authentication option available on the settings page.";

fn prompt(text: &str) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "prompt": text })
}

fn nudged(adopted: bool, text: &str) -> bool {
    let repo = TempDir::new("big-ask");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    if adopted {
        repo.write(".ai/config.yml", "key: KIT\n");
    }
    let answer = TestCall::new(prompt(text)).cwd(&repo.path("")).run(CHECK).expect("never a fault");
    assert!(!answer.is_refusal() && answer.printed.is_empty());
    answer.notes.starts_with("big ask detected")
}

/// `text` padded to `units` UTF-16 units.
fn padded(text: &str, units: usize) -> String {
    format!("{text}{}", ".".repeat(units - text.encode_utf16().count()))
}

#[test]
fn a_long_prompt_with_a_scope_signal_is_nudged() {
    for text in [BIG, FROM_SCRATCH, OVERHAUL] {
        assert!(nudged(true, text), "{text}");
        assert!(!nudged(false, text), "{text}");
    }
}

#[test]
fn a_prompt_starts_no_program_and_stays_in_its_time() {
    let repo = TempDir::new("big-ask-cost");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "");
    for text in [BIG, ROUTINE_LONG] {
        TestCall::new(prompt(text)).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("never a fault");
    }
}

#[test]
fn length_or_signal_alone_is_not_enough() {
    for text in ["fix the typo in the header", ROUTINE_LONG, "redesign the button", ""] {
        assert!(!nudged(true, text), "{text}");
    }
    assert!(nudged(true, &padded("redesign ", 150)));
    assert!(!nudged(true, &padded("redesign ", 149)));
}

#[test]
fn it_answers_as_the_javascript_does() {
    let adopted = |side: &Side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    // Case folding and word edges outside ASCII, and a length counted in UTF-16 units.
    let edges = [
        padded("REDESIGN ", 150),
        padded("redesign ", 149),
        padded("\u{17f}ystemwide ", 160),
        padded("éoverhaul ", 160),
        padded("overhauled ", 160),
        padded("endtoend 😀😀 ", 150),
        padded("throughout the app ", 160),
        padded("across the entirety ", 160),
    ];
    let mut cases: Vec<Value> = [BIG, FROM_SCRATCH, OVERHAUL, ROUTINE_LONG, ""].iter().map(|text| prompt(text)).collect();
    cases.extend(edges.iter().map(|text| prompt(text)));
    cases.push(json!({ "hook_event_name": "UserPromptSubmit" }));
    let reports = check_cases(CHECK, adopted, &cases);
    assert!(reports[0].javascript.stderr.contains("big ask detected"));
    check_cases(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted"), &cases[..1]);
}
