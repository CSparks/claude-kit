//! The port against the JavaScript on a repo that uses a framework with a crate index, then the cost of an ordinary call.

use hook_core::testing::{TempDir, TestCall};
use hook_parity::{compare, Side};
use hook_plan_exit_gate::CHECK;
use serde_json::{json, Value};

fn payload(plan: &str, cwd: &str) -> Value {
    json!({ "hook_event_name": "PreToolUse", "tool_name": "ExitPlanMode", "session_id": "parity", "cwd": cwd, "tool_input": { "plan": plan } })
}

#[test]
fn a_plan_is_judged_as_the_javascript_judges_it() {
    let framework = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
        side.write("repo/rapid-game/docs/CRATES.md", "| Crate | What |\n|---|---|\n| `rg-road` | roads |\n");
    };
    for (plan, refused) in [("add a road", true), ("add a road [framework-checked: rg-road]", false), ("[framework-checked: none apply: text only]", false), ("  ", false)] {
        let report = compare(CHECK, framework, |side| payload(plan, &side.repo));
        assert_eq!(report.javascript.status == 2, refused, "{plan}: {:?}", report.javascript);
        report.verdict.unwrap_or_else(|why| panic!("{plan}: {why}"));
    }
}

/// KIT-T2686: the JavaScript passes the crate name alone, so these stand without it.
#[test]
fn a_plan_that_adds_world_generation_names_its_machines() {
    let repo = TempDir::new("plan-exit-machines");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    repo.write(".gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
    repo.write("rapid-game/docs/CRATES.md", "| Crate | What |\n|---|---|\n| `rg-machines` | machines |\n| `rg-worldgen` | worlds |\n");
    let said = |plan: &str| {
        let call = TestCall::new(payload(plan, &repo.path(""))).cwd(&repo.path("")).kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
        call.run(CHECK).expect("a judged plan").refusal
    };
    let refusal = said("# Plan: cut the land\n[framework-checked: rg-worldgen]").expect("no machines named");
    assert!(refusal.contains("machines: terraces reads heights, roads") && refusal.contains("q gates plan"), "{refusal}");
    assert_eq!(said("# Plan: cut the land\n[framework-checked: rg-worldgen; machines: land reads roads]"), None);
    assert_eq!(said("# Plan: fix the land's seams\n[framework-checked: rg-worldgen]"), None);
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("plan-exit-cost");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let call = TestCall::new(payload("add a road", &repo.path(""))).cwd(&repo.path("")).kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
    call.assert_within(CHECK, CHECK.budget()).expect("an ordinary call");
}
