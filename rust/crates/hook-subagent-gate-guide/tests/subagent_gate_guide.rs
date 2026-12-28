//! The cases of the JavaScript tests that read this hook's own output (agent-gate-guide, rule-block, blocks-hit-check
//! and subagent-guide-size), each context also compared with the JavaScript hook on the same payload.

use hook_core::testing::TestCall;
use hook_parity::{compare, Report, Side};
use hook_session_rules::blocks_hit::BLOCKS_HIT_RULE;
use hook_session_rules::rule_block::read_rule_block;
use hook_subagent_gate_guide::CHECK;
use serde_json::{json, Value};

const SESSION: &str = "00000000-1111-2222-3333-444444444444";
const AGENT: &str = "a1b2c3d4e5f6a7b8c";
/// The largest SubagentStart context measured as delivered whole, less headroom (subagent-guide-size.test.mjs).
const CEILING: usize = 9823 - 500;

fn start(side: &Side) -> Value {
    json!({ "hook_event_name": "SubagentStart", "session_id": SESSION, "agent_id": AGENT, "agent_type": "general-purpose", "cwd": side.repo })
}

fn manifest(side: &Side) {
    side.write("repo/rust/Cargo.toml", "[workspace]\n");
}

fn tracked_manifest(side: &Side) {
    manifest(side);
    side.git(&["add", "rust/Cargo.toml"]);
}

fn agrees(report: &Report) {
    assert_eq!(report.first_difference, None, "{report:#?}");
    assert_eq!(report.javascript.status, 0, "{report:#?}");
}

fn context(report: &Report) -> String {
    let printed: Value = serde_json::from_str(&report.rust.stdout).expect("one JSON document");
    assert_eq!(printed["hookSpecificOutput"]["hookEventName"], "SubagentStart");
    printed["hookSpecificOutput"]["additionalContext"].as_str().expect("context").to_string()
}

#[test]
fn a_plain_repo_gets_the_rules_the_report_rule_and_the_guide_in_order() {
    let report = compare(CHECK, |_| {}, start);
    agrees(&report);
    let added = context(&report);
    let block = read_rule_block(&hook_parity::kit_root()).expect("the kit's rules").text();
    assert!(added.starts_with(&format!("{block}\n{BLOCKS_HIT_RULE}\n")), "{added}");
    let at = |part: &str| added.find(part).unwrap_or_else(|| panic!("missing: {part}"));
    assert!(at("waits by itself, up to 240 s") < at("`builds --log [project]") && at("`builds --log [project]") < at(BLOCKS_HIT_RULE));
    assert!(at(BLOCKS_HIT_RULE) < at("REFUSED SHELL SEARCH OR READ"));
    assert!(added.contains(&format!("'{SESSION}|{AGENT}'")) && !added.contains("build-shims"), "{added}");
    assert!(added.len() <= CEILING, "{} bytes", added.len());
}

#[test]
fn a_tracked_manifest_gives_the_whole_cargo_prefix() {
    let report = compare(CHECK, tracked_manifest, start);
    agrees(&report);
    let added = context(&report);
    assert!(added.contains(&format!("`export CLAUDE_KIT_BUILD_WRITER='{SESSION}|{AGENT}'; export PATH=")), "{added}");
    assert!(added.len() <= CEILING, "{} bytes", added.len());
}

#[test]
fn an_untracked_manifest_gives_no_cargo_prefix() {
    let report = compare(CHECK, manifest, start);
    agrees(&report);
    assert!(!context(&report).contains("build-shims"));
}

#[test]
fn a_payload_without_a_session_gives_no_build_line() {
    let report = compare(CHECK, tracked_manifest, |s| json!({ "hook_event_name": "SubagentStart", "cwd": s.repo }));
    agrees(&report);
    assert!(!context(&report).contains("CLAUDE_KIT_BUILD_WRITER='"));
}

#[test]
fn a_payload_without_a_cwd_reads_the_working_directory() {
    let report = compare(CHECK, |_| {}, |_| json!({ "hook_event_name": "SubagentStart", "session_id": SESSION }));
    agrees(&report);
    assert!(!context(&report).is_empty());
}

#[test]
fn a_repo_that_has_not_adopted_the_kit_is_told_nothing() {
    let report = compare(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("store"), start);
    agrees(&report);
    assert_eq!(report.rust.stdout, "");
}

/// The added context on a repo that `prepare` made, given at the cost the check states.
fn context_within_budget(prepare: impl FnOnce(&Side)) -> String {
    let side = Side::new("own");
    prepare(&side);
    let mut call = TestCall::new(start(&side)).cwd(&side.repo).kit_root(&hook_parity::kit_root());
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    format!("{:?}", call.assert_within(CHECK, CHECK.budget()).expect("an answer"))
}

#[test]
fn the_cargo_prefix_follows_the_index_with_no_program() {
    assert!(context_within_budget(tracked_manifest).contains("build-shims"));
    assert!(!context_within_budget(manifest).contains("build-shims"), "it is not tracked");
    assert!(!context_within_budget(|side| {
        side.write("repo/my-Cargo.toml", "");
        side.git(&["add", "my-Cargo.toml"]);
    })
    .contains("build-shims"));
}

#[test]
fn an_index_only_git_can_read_is_asked_of_git() {
    let side = Side::new("version-4");
    tracked_manifest(&side);
    side.git(&["update-index", "--index-version", "4"]);
    let mut call = TestCall::new(start(&side)).cwd(&side.repo).kit_root(&hook_parity::kit_root());
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    assert!(format!("{:?}", call.run(CHECK).expect("an answer")).contains("build-shims"));
}

#[test]
fn rules_that_cannot_be_read_fail_the_check() {
    let side = Side::new("no-rules");
    let mut call = TestCall::new(start(&side)).cwd(&side.repo).kit_root(&format!("{}/no-kit", side.dir));
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    let verdict = call.run(CHECK);
    let error = verdict.expect_err("no rules").to_string();
    assert!(error.contains("rule-block.mjs"), "{error}");
}
