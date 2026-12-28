//! The cases of hooks/rules-start.test.mjs that read this hook's own output, and the comparison with the JavaScript.
//! The registration cases there belong to the wiring table of hook-core.

use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, kit_root, Side};
use hook_rules_start::CHECK;
use hook_session_rules::rule_block::read_rule_block;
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
fn every_start_prints_the_whole_block_once() {
    let block = read_rule_block(&kit_root()).expect("the kit's rules").text();
    for source in SOURCES {
        assert_eq!(printed(&kit_root(), source), format!("{block}\n"), "{source}");
    }
}

#[test]
fn every_start_ends_with_how_edits_and_builds_go_together() {
    for source in SOURCES {
        let said = printed(&kit_root(), source);
        let (_, builds) = said.split_once("\n=== EDITS AND BUILDS ===\n").expect("the build rules");
        assert!(builds.contains("waits by itself, up to 240 s") && builds.contains("`builds --log [project]"), "{builds}");
    }
}

#[test]
fn a_start_starts_no_program_and_stays_in_its_time() {
    let call = TestCall::new(start("startup")).kit_root(&kit_root());
    call.assert_within(CHECK, CHECK.budget()).expect("never a fault");
}

#[test]
fn a_block_that_cannot_be_read_is_said() {
    let bare = TempDir::new("rules-start");
    let said = printed(&bare.path(""), "startup");
    assert!(said.starts_with("!! STANDING RULES NOT PRINTED (KIT-D201): the rules block could not be loaded ("), "{said}");
    assert!(said.ends_with("). Read hooks/lib/rule-block.mjs in the claude-kit runtime and tell the maintainer.\n"), "{said}");
}

#[test]
fn it_answers_as_the_javascript_does() {
    let adopted = |side: &Side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let mut cases: Vec<Value> = SOURCES.iter().map(|source| start(source)).collect();
    cases.push(json!({ "hook_event_name": "SessionStart" }));
    let reports = check_cases(CHECK, adopted, &cases);
    assert!(reports[0].javascript.stdout.len() > 1000);
    check_cases(CHECK, |_| {}, &[start("startup")]);
}
