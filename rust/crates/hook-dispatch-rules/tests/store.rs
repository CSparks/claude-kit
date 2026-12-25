//! The rules that read files, on a fixture checkout and a fixture kit, against the JavaScript originals.

mod common;

use std::time::{SystemTime, UNIX_EPOCH};

use common::{fixture, kit_root, node_with, Checkout};
use hook_dispatch_rules::capability_stale::{stale_block, stale_notice, stale_state};
use hook_dispatch_rules::commit_cite_keys::foreign_cite_problem;
use hook_dispatch_rules::dispatch_difficulty::difficulty_check;
use hook_dispatch_rules::dispatch_escalation::escalation_block;
use hook_dispatch_rules::dispatch_label::label_problems;
use hook_dispatch_rules::dispatch_rulings::rulings_block;
use hook_dispatch_rules::model_lineup::capability_status;
use hook_dispatch_rules::refused_draft::{draft_line, save_refused_draft};
use hook_dispatch_rules::store_docs::store_docs;
use hook_dispatch_rules::Dispatch;
use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::cache::testing::hydrated;
use serde_json::{json, Value};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_millis() as i64
}

/// A checkout with decisions (one replaced whole), a closed ticket and a submodule that has its own key.
fn store(name: &str) -> Checkout {
    let checkout = fixture(name);
    checkout.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    checkout.write(".ai/decisions/KIT-D001-old.md", "---\nid: KIT-D001\ntitle: The old way\n---\n1. Ship weekly.\n");
    checkout.write(".ai/decisions/KIT-D002-new.md", "---\nid: KIT-D002\nsupersedes: KIT-D001\n---\n1. Ship daily.\n");
    checkout.write(".ai/decisions/KIT-D003-both.md", "---\nid: KIT-D003\ntitle: Two rules\n---\n1. Test by night.\n2. Build by day.\n3. Rest.\n");
    checkout.write(".ai/decisions/KIT-D004-one.md", "---\nid: KIT-D004\ntitle: Builds\namends: KIT-D003#2, KIT-D002 (clause 7)\n---\n1. Build at noon.\n");
    checkout.write(".ai/tickets/KIT-T9003-closed.md", "---\nid: KIT-T9003\ntitle: Closed\nstatus: done\n---\n");
    checkout.write(".gitmodules", "[submodule \"sub\"]\n\tpath = sub\n\turl = ../sub\n");
    checkout.write("sub/.ai/config.yml", "ids:\n  key: \"SUB\"\n");
    checkout
}

/// A kit whose capability table is this kit's with every row's evidence dated 2020.
fn old_kit(name: &str) -> Checkout {
    let kit = fixture(name);
    let config = std::fs::read_to_string(format!("{}/.ai/config.yml", kit_root())).expect("the kit config");
    let dated = regex::Regex::new(r"evidence: \d{4}-\d{2}-\d{2}").expect("a pattern").replace_all(&config, "evidence: 2020-01-01");
    kit.write(".ai/config.yml", &dated);
    kit.write(".ai/model-lineup.json", "{\"refreshed\":\"2020-01-01\",\"models\":[\"claude-opus-9-0\"]}");
    kit
}

#[test]
fn the_file_rules_answer_as_the_javascript_does() {
    let checkout = store("store");
    let kit = old_kit("old-kit");
    let root = checkout.root.as_str();
    let now = now_ms();
    let commits: [(&[&str], &str); 5] = [
        (&[], "git commit -m \"fix (implements MAR-T035)\""),
        (&[], "git commit -m \"implements KIT-T001; see MAR-T035\""),
        (&[], "git commit -m \"implements SUB-T007\""),
        (&["sub"], "git commit -m \"implements SUB-T007\""),
        (&[], "git commit -m \"no id\""),
    ];
    let inputs = [
        json!({ "prompt": "fix the lap counter", "subagent_type": "general-purpose" }),
        json!({ "prompt": "[job: research] [model-refresh: 2027-01-05] write research/models-capability-2027-01-05.md [paths: research/]" }),
    ];
    let registry = format!("{root}/registry.json");
    checkout.write("registry.json", "{\"projects\":{}}");
    let missing = format!("{root}/no-kit");
    let vars = [("CLAUDE_KIT_LADDER_ROOT", kit.root.as_str()), ("CLAUDE_KIT_REGISTRY", registry.as_str())];
    let request = json!({ "root": root, "now": now, "commits": commits, "inputs": inputs, "missing": missing });
    let js = node_with("store.mjs", &request.to_string(), &vars);
    assert_eq!(js["noTable"], "throws", "the JavaScript reader reads a missing table as an empty one");

    let mut env = hydrated(root);
    for (name, value) in vars {
        env.set(name, value);
    }
    let kit_root = kit_root();
    let clock = Clock::fixed(now, Clock::system().utc_offset_secs);

    let docs = store_docs(&env, root).expect("a database");
    let ids: Vec<&str> = docs.iter().map(|d| d.doc.id.as_str()).collect();
    assert_eq!(ids, ["KIT-D002", "KIT-D003", "KIT-D004", "KIT-T9001", "KIT-T9002"], "the replaced decision and the closed ticket are left out");
    let replaced: Vec<&[u64]> = docs.iter().take(3).map(|d| d.replaced.as_slice()).collect();
    assert_eq!(replaced, [&[7][..], &[2], &[]], "the clauses the `amends:` line names, the decisions still in force");
    assert!(docs[0].doc.text.contains("Ship daily."), "the text comes with the item: {}", docs[0].doc.text);
    assert_eq!(json!(docs.iter().map(|d| json!([d.doc.id, d.doc.kind, d.doc.title, d.replaced])).collect::<Vec<_>>()), js["docs"]);

    let cites: Vec<Value> = commits
        .iter()
        .map(|(changed, command)| {
            let changed: Vec<String> = changed.iter().map(|c| c.to_string()).collect();
            foreign_cite_problem(root, &changed, command, &env).map_or(Value::Null, |f| json!({ "cited": f.cited, "expected": f.expected }))
        })
        .collect();
    let judged: Vec<bool> = cites.iter().map(|c| !c.is_null()).collect();
    assert_eq!(judged, [true, false, true, false, false]);
    assert_eq!(json!(cites), js["cites"]);

    let status = capability_status(&env, &kit_root, now).expect("a readable table");
    assert!(status.stale);
    let mine = json!([status.stale, status.reasons, status.age_days, status.as_of, status.oldest_job, status.refresh_days, status.newest_known, status.newer_than_aliases]);
    assert_eq!(mine, js["status"]);

    let blocks: Vec<Option<String>> = inputs
        .iter()
        .map(|input| {
            let prompt = input["prompt"].as_str().expect("a prompt");
            stale_block(&Dispatch { root, input, prompt, env: &env, kit_root: &kit_root }, "F", clock).expect("a readable table")
        })
        .collect();
    assert!(blocks[0].is_some() && blocks[1].is_none(), "only the reassessment passes: {blocks:?}");
    assert_eq!(json!(blocks), js["blocks"]);

    let (chris, session) = stale_notice(stale_state(&status).unwrap_or("near"), &status, clock, &env, &kit_root);
    assert_eq!(json!([chris, session]), js["notice"]);
}

#[test]
fn an_unreadable_capability_table_is_an_error_and_never_an_empty_table() {
    let checkout = fixture("no-table");
    let root = checkout.root.as_str();
    let missing = format!("{root}/no-kit");
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_LADDER_ROOT", &missing);
    let input = json!({ "prompt": "[job: build] fix the lap counter", "subagent_type": "general-purpose", "model": "opus" });
    let call = Dispatch { root, input: &input, prompt: "[job: build] fix the lap counter", env: &env, kit_root: &missing };
    assert!(stale_block(&call, "F", Clock::system()).is_err());
    assert!(escalation_block(&call, false, "F").is_err());
    assert!(difficulty_check(&call, "", "F", now_ms()).is_err());
    assert!(label_problems(&call, &json!({})).is_err());
}

#[test]
fn a_readable_table_refuses_nothing_on_its_own_account() {
    let checkout = fixture("with-table");
    let env = Env::from_process();
    let kit_root = kit_root();
    let prompt = "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m] fix the lap counter";
    let input = json!({ "prompt": prompt, "subagent_type": "general-purpose", "model": "opus", "description": "" });
    let call = Dispatch { root: &checkout.root, input: &input, prompt, env: &env, kit_root: &kit_root };
    assert!(escalation_block(&call, false, "F").is_ok());
    assert!(difficulty_check(&call, "", "F", now_ms()).is_ok());
    assert!(label_problems(&call, &json!({})).is_ok());
}

#[test]
fn a_refused_call_is_saved_once_per_refusal() {
    let state = fixture("drafts");
    let mut env = Env::from_process();
    // The home folder is the fallback of the state folder: both point into the fixture.
    for name in ["CLAUDE_KIT_TURN_STATE", "HOME", "USERPROFILE"] {
        env.set(name, &state.root);
    }
    let draft = json!({ "prompt": "x" });
    let first = save_refused_draft("agent", &draft, "toolu_1", 7, &env);
    assert!(first.starts_with(&state.root) && first.contains("agent-toolu_1-"), "{first}");
    assert_ne!(save_refused_draft("agent", &draft, "toolu_1", 7, &env), first);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&first).expect("saved")).expect("JSON");
    assert_eq!(saved, draft);
    assert!(save_refused_draft("agent", &draft, "", 7, &env).contains("agent-7-"));
    assert!(draft_line("agent", &first).contains(&first));
    assert!(draft_line("agent", "").contains("<file.json>"));
}

#[test]
fn a_rulings_check_with_no_database_says_so() {
    let checkout = store("no-database");
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_DB", &format!("{}/no.sqlite", checkout.root));
    let input = json!({ "prompt": "[job: plan] design the replay file" });
    let call = Dispatch { root: &checkout.root, input: &input, prompt: input["prompt"].as_str().expect("a prompt"), env: &env, kit_root: &checkout.root };
    let why = rulings_block(&call, "F", 0, "u").expect_err("there is no database");
    assert!(why.to_string().starts_with("could not check: the work-item database did not answer"), "{why}");
}
