//! The Rust rules and the JavaScript originals answer the same on one corpus (tests/corpus.json), in one node process.

mod common;

use common::{kit_root, node, strings, CORPUS};
use hook_dispatch_rules::dispatch_worldgen::MACHINES_WANT;
use hook_dispatch_rules::gate_protocol::{gate_digest, gate_names, gate_text, Protocol};
use hook_dispatch_rules::question_clause_grounding::{clause_misses, closest_decisions, numbered_clauses, CLAUSE_BAR};
use hook_dispatch_rules::store_docs::StoreDoc;
use hook_dispatch_rules::{
    commit_cite_keys, dispatch_background_run, dispatch_brief, dispatch_decisions, dispatch_lessons, dispatch_path_restore,
    dispatch_readonly_orders, dispatch_seeds, dispatch_tests, dispatch_ui, model_lineup, question_ready, question_standalone, shared_run, stems,
};
use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::questions::question_grounding::Doc;
use kit_store::tickets::gate_tokens::COMMIT_FOREIGN;
use serde_json::{json, Value};

fn pair(found: Option<(String, String)>) -> Value {
    found.map_or(Value::Null, |(noun, sizing)| json!([noun, sizing]))
}

fn rust_answers(prompt: &str, next: &str) -> Value {
    let named = dispatch_seeds::seeds_named(prompt);
    let asked = [json!({ "header": "H", "question": next })];
    let alone = json!([{ "question": prompt, "options": [{ "label": "L", "description": next }] }]);
    json!({
        "runOrders": dispatch_readonly_orders::read_only_orders(prompt),
        "writeOrders": dispatch_readonly_orders::read_only_write_orders(prompt),
        "ordersBlock": dispatch_readonly_orders::read_only_orders_block("claude-kit:analyst", prompt, "F"),
        "pathRestore": dispatch_path_restore::path_restore_block(prompt, "F"),
        // The JavaScript still sends the copy into the build folder.
        "background": dispatch_background_run::background_run_block(prompt, "F")
            .map(|told| told.replace("target/run/", "target/debug/").replace("out of the build folder", "beside itself")),
        "seedsNamed": (named != u64::MAX).then_some(named),
        "procedural": dispatch_seeds::procedural(prompt),
        "critique": dispatch_seeds::critique_order(prompt),
        "testRuns": dispatch_tests::test_run_orders(prompt),
        "wholeSuite": dispatch_tests::whole_suite_orders(prompt),
        "ui": pair(dispatch_ui::ui_match(prompt, false)),
        "uiStrict": pair(dispatch_ui::ui_match(prompt, true)),
        "lessons": dispatch_lessons::lessons_work(prompt),
        "gate": dispatch_decisions::touches_gate(prompt),
        "variant": dispatch_brief::is_variant(prompt),
        "stems": stems::stem_words(prompt),
        "run": shared_run::longest_shared_run(prompt, next),
        "cites": commit_cite_keys::cited_keys(prompt),
        "ready": question_ready::readiness_problems(prompt, &asked, false).into_iter().map(|p| json!([p.part, p.wanted])).collect::<Vec<_>>(),
        "alone": question_standalone::standalone_problems(&alone).into_iter().map(|p| json!([p.header, p.place, p.why])).collect::<Vec<_>>(),
    })
}

fn dateless(text: &str) -> String {
    let re = regex::Regex::new(r"\[model-refresh: [0-9]{4}-[0-9]{2}-[0-9]{2}\]").expect("a pattern");
    re.replace_all(text, "[model-refresh: DATE]").into_owned()
}

fn docs(corpus: &Value) -> Vec<StoreDoc> {
    let field = |d: &Value, key: &str| d[key].as_str().expect("a field").to_string();
    corpus["docs"]
        .as_array()
        .expect("docs")
        .iter()
        .map(|d| StoreDoc {
            doc: Doc { id: field(d, "id"), kind: field(d, "kind"), title: field(d, "title"), text: field(d, "text") },
            replaced: d["replaced"].as_array().expect("numbers").iter().filter_map(Value::as_u64).collect(),
        })
        .collect()
}

#[test]
fn the_rules_answer_as_the_javascript_does() {
    let corpus: Value = serde_json::from_str(CORPUS).expect("the corpus is JSON");
    let js = node("parity.mjs", CORPUS);
    let mut differences = Vec::new();

    let prompts = strings(&corpus["prompts"]);
    for (i, prompt) in prompts.iter().enumerate() {
        let rust = rust_answers(prompt, &prompts[(i + 1) % prompts.len()]);
        for (key, mine) in rust.as_object().expect("an object") {
            let theirs = &js["prompts"][i][key];
            if mine != theirs {
                differences.push(format!("{key} on {prompt:?}\n  js:   {theirs}\n  rust: {mine}"));
            }
        }
    }

    let docs = docs(&corpus);
    for (i, doc) in docs.iter().enumerate() {
        let mine = json!(numbered_clauses(&doc.doc.text).into_iter().map(|c| json!([c.n, c.clause])).collect::<Vec<_>>());
        if mine != js["clauses"][i] {
            differences.push(format!("clauses of {}\n  js:   {}\n  rust: {mine}", doc.doc.id, js["clauses"][i]));
        }
    }
    let closest: Vec<Value> = closest_decisions(&docs, &corpus["questions"], "").into_iter().map(|m| json!([m.id, m.tier, m.score, m.clause, m.stems, m.headers])).collect();
    let misses: Vec<Value> = clause_misses(&docs, &corpus["questions"], "", CLAUSE_BAR).into_iter().map(|m| json!([m.id, m.score, m.clause, m.stems, m.rare])).collect();
    let versions: Vec<Value> = strings(&corpus["models"]).iter().map(|id| model_lineup::model_version(id).map_or(Value::Null, |v| json!([v.family, v.version, v.label]))).collect();
    for (key, mine) in [("closest", json!(closest)), ("misses", json!(misses)), ("versions", json!(versions))] {
        // A whole number is one value in JavaScript however it is written.
        let same = mine.to_string().replace(".0,", ",") == js[key].to_string().replace(".0,", ",");
        if !same {
            differences.push(format!("{key}\n  js:   {}\n  rust: {mine}", js[key]));
        }
    }

    let env = Env::from_process();
    let root = kit_root();
    let protocol = Protocol { env: &env, kit_root: &root, clock: Clock::fixed(0, 0) };
    for name in gate_names() {
        // The JavaScript still starts the program in the build folder (KIT-T2661), asks for no machines (KIT-T2686) and
        // names no tag for a joint landing (KIT-T2702).
        let mine = gate_text(&protocol, name, None).expect("a readable table").expect("a known gate");
        let mine = mine.split('\n').filter(|line| !line.contains(COMMIT_FOREIGN.name)).collect::<Vec<_>>().join("\n");
        let mine = mine.replace("start its copy `target/run/", "start `target/debug/").replace(&format!("; {MACHINES_WANT}"), "");
        let theirs = js["gates"][name].as_str().expect("the gate text");
        let (mine, theirs) = (dateless(&mine), dateless(theirs));
        if mine != theirs {
            let line = mine.lines().zip(theirs.lines()).find(|(a, b)| a != b);
            differences.push(format!("gate {name}: {} vs {} lines, first difference (rust, js): {line:?}", mine.lines().count(), theirs.lines().count()));
        }
    }
    let joint_landing = format!("; {}: {}", COMMIT_FOREIGN.name, COMMIT_FOREIGN.form);
    let digest: Vec<String> = gate_digest(&protocol).iter().map(|l| dateless(l).replace(&joint_landing, "")).collect();
    let theirs: Vec<String> = strings(&js["digest"]).iter().map(|l| dateless(l)).collect();
    if digest != theirs {
        differences.push(format!("digest\n  js:   {theirs:?}\n  rust: {digest:?}"));
    }

    assert!(differences.is_empty(), "{} differences\n{}", differences.len(), differences.join("\n"));
}

#[test]
fn an_unknown_gate_has_no_text() {
    let env = Env::empty(cfg!(windows));
    let root = kit_root();
    let protocol = Protocol { env: &env, kit_root: &root, clock: Clock::fixed(0, 0) };
    assert_eq!(gate_text(&protocol, "nope", None).expect("no read needed"), None);
}
