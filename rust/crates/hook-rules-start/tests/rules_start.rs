//! The cases of hooks/rules-start.test.mjs that read this hook's own output, and the comparison with the JavaScript.
//! The registration cases there belong to the wiring table of hook-core.

use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, kit_root, Side};
use hook_rules_start::CHECK;
use hook_session_rules::rule_block::rules_message;
use kit_base::Env;
use kit_store::rules::shown::Shown;
use serde_json::{json, Value};

const SOURCES: [&str; 4] = ["startup", "resume", "clear", "compact"];

fn start(source: &str) -> Value {
    json!({ "hook_event_name": "SessionStart", "source": source })
}

fn printed(root: &str, source: &str) -> String {
    let answer = TestCall::new(start(source)).kit_root(root).run(CHECK).expect("never a fault");
    assert!(!answer.is_refusal() && answer.faults.is_empty());
    answer.printed
}

#[test]
fn every_start_prints_the_whole_message_once() {
    let rules = rules_message(&kit_root()).expect("the kit's rules");
    for source in SOURCES {
        assert_eq!(printed(&kit_root(), source), format!("{rules}\n"), "{source}");
    }
}

#[test]
fn a_start_that_emptied_the_conversation_forgets_what_was_shown() {
    for (source, is_kept) in [("startup", true), ("resume", true), ("clear", false), ("compact", false)] {
        let home = TempDir::new("rules-start-shown");
        let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", home.path("state").as_str()), ("USERPROFILE", &home.path("home")), ("HOME", &home.path("home"))]);
        let shown = Shown { rules: vec!["a".to_string()], refused: false };
        shown.keep(&env, "s1", "");
        let mut payload = start(source);
        payload["session_id"] = json!("s1");
        let call = TestCall::new(payload).kit_root(&kit_root()).env("CLAUDE_KIT_TURN_STATE", &home.path("state")).env("USERPROFILE", &home.path("home")).env("HOME", &home.path("home"));
        call.run(CHECK).expect("never a fault");
        assert_eq!(Shown::read(&env, "s1", "") == shown, is_kept, "{source}");
    }
}

#[test]
fn a_start_starts_no_program_and_stays_in_its_time() {
    let call = TestCall::new(start("startup")).kit_root(&kit_root());
    call.assert_within(CHECK, CHECK.budget()).expect("never a fault");
}

#[test]
fn a_register_that_cannot_be_read_is_said() {
    let bare = TempDir::new("rules-start");
    let said = printed(&bare.path(""), "startup");
    assert!(said.starts_with("!! STANDING RULES NOT PRINTED (KIT-D201): the rule register could not be read ("), "{said}");
    assert!(said.ends_with("). Read docs/rules/register.tsv in the claude-kit runtime and tell the maintainer.\n"), "{said}");
}

#[test]
fn it_answers_as_the_javascript_does() {
    let adopted = |side: &Side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let mut cases: Vec<Value> = SOURCES.iter().map(|source| start(source)).collect();
    cases.push(json!({ "hook_event_name": "SessionStart" }));
    let reports = check_cases(CHECK, adopted, &cases);
    assert!(reports[0].javascript.stdout.contains("Work only from a bill he signed"));
    check_cases(CHECK, |_| {}, &[start("startup")]);
}
