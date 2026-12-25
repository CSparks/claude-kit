//! Every block builder refuses as its JavaScript original does, whole text, on a fixture checkout of a rapid-game game.
//! The checkout has its own project registry and work-item database, so nothing is read outside it.

mod common;

use common::{fixture, kit_root, node_with, strings, CORPUS};
use hook_dispatch_rules::dispatch_difficulty::{difficulty_check, DifficultyVerdict};
use hook_dispatch_rules::dispatch_label::{label_block_text, label_problems};
use hook_dispatch_rules::{
    dispatch_brief, dispatch_conformance, dispatch_decisions, dispatch_escalation, dispatch_framework, dispatch_lessons,
    dispatch_rulings, dispatch_seeds, dispatch_tests, dispatch_tree_project, dispatch_ui, Dispatch,
};
use kit_base::clock::Clock;
use kit_base::identity::resolve_user;
use kit_store::cache::testing::hydrated;
use serde_json::{json, Value};

const CALLS: &str = include_str!("calls.json");
const NOW_MS: i64 = 1_900_000_000_000;
const INPUTS: [(&str, &str, &str); 4] = [
    ("claude-kit:implementer", "[Opus 5.0] do the work", "opus"),
    ("claude-kit:analyst", "design the thing", "sonnet"),
    ("Plan", "plan", ""),
    ("general-purpose", "", "haiku"),
];

fn verdict(v: DifficultyVerdict) -> Value {
    json!({ "block": v.block, "warn": v.warn })
}

fn rust_answers(call: &Dispatch, transcript: &str, cites: bool, user: &str) -> Value {
    let problems = label_problems(call, &json!({})).expect("a readable table");
    let escalation = |read_only| dispatch_escalation::escalation_block(call, read_only, "F").expect("a readable table").expect("a database");
    json!({
        "seeds": dispatch_seeds::seeds_block(call, "F"),
        "ui": dispatch_ui::ui_block(call, "F"),
        "tests": dispatch_tests::tests_block(call, "F"),
        "lessons": dispatch_lessons::lessons_block(call, "F"),
        "conformance": dispatch_conformance::conformance_block(call, "F"),
        "escalation": escalation(false),
        "escalationReadOnly": escalation(true),
        "decisions": dispatch_decisions::decisions_block(call, "F").expect("a database"),
        "framework": dispatch_framework::framework_block(call, "F"),
        // The JavaScript ages a note from the wall clock, so this side does too.
        "rulings": dispatch_rulings::rulings_block(call, "F", Clock::system().now_ms, user).expect("a database"),
        "brief": cites.then(|| dispatch_brief::brief_block(call, &[], "F")).flatten(),
        "warned": verdict(difficulty_check(call, "", "F", NOW_MS).expect("a readable table")),
        "enforced": verdict(difficulty_check(call, transcript, "F", NOW_MS).expect("a readable table")),
        "tree": dispatch_tree_project::tree_project_block(call, false, "F"),
        "label": (!problems.is_empty()).then(|| label_block_text(&problems)),
    })
}

#[test]
fn every_block_refuses_as_the_javascript_does() {
    let corpus: Value = serde_json::from_str(CORPUS).expect("the corpus is JSON");
    let briefs = strings(&serde_json::from_str(CALLS).expect("the calls are JSON"));
    // Only the fixture's own tickets are cited, so no lookup leaves the fixture for the project registry.
    let prompts = briefs.iter().map(|p| (p.clone(), true)).chain(strings(&corpus["prompts"]).into_iter().map(|p| (p, false)));
    let calls: Vec<(Value, bool)> = prompts
        .flat_map(|(prompt, cites)| {
            INPUTS.map(|(kind, description, model)| (json!({ "subagent_type": kind, "description": description, "model": model, "prompt": prompt }), cites))
        })
        .collect();

    let checkout = fixture("blocks");
    let root = checkout.root.clone();
    checkout.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    checkout.write(
        ".ai/decisions/KIT-D010-replay-storage-model.md",
        "---\nid: KIT-D010\ntitle: Replays use one storage model, a file per replay\n---\n1. The storage of replays is one file per replay.\n",
    );
    checkout.write("registry.json", "{\"projects\":{}}");
    let registry = format!("{root}/registry.json");
    let transcript = format!("{root}/transcript.jsonl");
    let request = json!({
        "root": root,
        "transcript": transcript,
        "now": NOW_MS,
        "calls": calls.iter().map(|(input, cites)| json!({ "input": input, "cites": cites })).collect::<Vec<_>>(),
    });
    let js = node_with("blocks.mjs", &request.to_string(), &[("CLAUDE_KIT_REGISTRY", &registry)]);

    let mut env = hydrated(&root);
    env.set("CLAUDE_KIT_REGISTRY", &registry);
    let kit = kit_root();
    let user = resolve_user(&env, None);
    let mut differences = Vec::new();
    let mut refusals = std::collections::BTreeMap::<String, usize>::new();
    for (i, (input, cites)) in calls.iter().enumerate() {
        let prompt = input["prompt"].as_str().expect("a prompt");
        let call = Dispatch { root: &root, input, prompt, env: &env, kit_root: &kit };
        for (key, mine) in rust_answers(&call, &transcript, *cites, &user).as_object().expect("an object") {
            if !mine.is_null() {
                *refusals.entry(key.clone()).or_default() += 1;
            }
            let theirs = &js[i][key];
            if mine != theirs {
                differences.push(format!("{key} on {input}\n  js:   {theirs}\n  rust: {mine}"));
            }
        }
    }
    println!("{} calls; refusals per block: {refusals:?}", calls.len());
    for block in ["decisions", "escalation", "brief", "rulings", "framework"] {
        assert!(refusals.contains_key(block), "{block} never refused, so it was not compared: {refusals:?}");
    }
    let shown: Vec<&String> = differences.iter().take(25).collect();
    assert!(differences.is_empty(), "{} differences, the first: {shown:#?}", differences.len());
}
