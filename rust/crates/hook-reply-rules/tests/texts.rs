//! Every reply text of the hook tests read by the JavaScript and by this crate, compared whole.

mod common;

use std::collections::BTreeMap;

use hook_reply_rules::open_bug_handover::{self as bug, Blocking, Bug};
use hook_reply_rules::prose_ask::{own_voice, prose_ask_matches, ProseAsk};
use hook_reply_rules::red_test_report::{explains_fix, red_test_reports, RedReport};
use hook_reply_rules::stop_rules_config::CLOSING_DEFAULTS;
use hook_reply_rules::{announced_landings, asked_detect, asked_notice, closing_reply, open_work, red_by_design_match, turn_transcript};
use kit_store::questions::red_by_design::RedEntry;
use serde_json::{json, Value};

const LANDED: &str = "land the road widths";

fn prose(m: &ProseAsk) -> Value {
    let mut out = json!({ "sentence": m.sentence, "phrase": m.phrase, "hard": m.hard });
    if let Some(discussable) = m.discussable {
        out["discussable"] = discussable.into();
    }
    out
}

fn reports(list: &[RedReport]) -> Value {
    list.iter().map(|r| json!({ "sentence": r.sentence, "phrase": r.phrase })).collect()
}

fn entry(test: &str) -> RedEntry {
    RedEntry {
        test: test.to_string(),
        decided_by: Vec::new(),
        reason: String::new(),
        owner: String::new(),
        date: String::new(),
        file: String::new(),
    }
}

fn ours(text: &str, question: &str) -> Value {
    let matched = vec!["src/road.rs".to_string()];
    let open = Bug { id: "KIT-T1759", title: "the frontage census reports wrong road widths", matched: &matched };
    let entries = [entry("tests/road_geometry.test.mjs"), entry("frontage-census"), entry("junction")];
    let red = red_test_reports(text, false);
    let blocking = match bug::still_blocking(text, &open, LANDED) {
        None => "",
        Some(Blocking::Handover) => "handover",
        Some(Blocking::Unmentioned) => "unmentioned",
    };
    json!({
        "text": text,
        "question": question,
        "prose": prose_ask_matches(text).iter().map(prose).collect::<Vec<_>>(),
        "own": own_voice(text),
        "asked": asked_detect::questions_in(text),
        "red": reports(&red),
        "redRaw": reports(&red_test_reports(text, true)),
        "unlisted": reports(&red_by_design_match::unlisted_reports(red.clone(), text, &entries)),
        "explains": explains_fix(text),
        "offers": bug::offers_to_try(text),
        "uat": bug::has_uat_line(text),
        "noTest": bug::no_test_reason(text),
        "offerSentences": bug::offer_sentences(text),
        "elsewhere": bug::offers_only_elsewhere(text, LANDED),
        "names": bug::names_bug(text, &open),
        "blocking": blocking,
        "expand": closing_reply::expand_asked(text),
        "problems": closing_reply::closing_problems(text, question),
        "overages": closing_reply::length_overages(text, &CLOSING_DEFAULTS),
        "shortening": closing_reply::shortening(text),
        "answersLine": asked_notice::is_answers_line(text),
        "stop": open_work::told_to_stop(text),
        "notice": turn_transcript::is_system_notice(text),
        "shas": announced_landings::shas_in(text),
    })
}

#[test]
fn a_test_said_to_fail_without_its_fix_is_proof_and_no_report() {
    for proof in ["A new test fails without the fix.", "The added test failed without this one-line change."] {
        assert!(red_test_reports(proof, false).is_empty(), "{proof}");
    }
    assert!(red_test_reports("The test fails without network access.", false).len() == 1);
}

#[test]
fn a_very_long_reply_is_still_read_to_its_end() {
    let reply = format!("{}You can try it now.\nUAT: open the game. 3 tests failed.", "plain words of a long report. ".repeat(20_000));
    assert!(bug::offers_to_try(&reply));
    assert!(bug::has_uat_line(&reply));
    assert!(red_test_reports(&reply, false).len() == 1);
    assert!(prose_ask_matches(&format!("{reply}\nShould I push it?")).len() == 1);
}

#[test]
fn every_reply_text_reads_as_the_javascript_reads_it() {
    let theirs = common::oracle("texts.mjs", &[], &[]);
    let cases = theirs.as_array().expect("a list of cases");
    let mut differences: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut asking = 0;
    for case in cases {
        let (text, question) = (case["text"].as_str().unwrap_or(""), case["question"].as_str().unwrap_or(""));
        let mine = ours(text, question);
        asking += usize::from(mine["prose"].as_array().is_some_and(|a| !a.is_empty()));
        for (key, value) in case.as_object().expect("a case") {
            if &mine[key] != value {
                let shown = format!("{text:?}\n  js:   {value}\n  rust: {}", mine[key]);
                differences.entry(key.clone()).or_default().push(shown);
            }
        }
    }
    let report: Vec<String> = differences
        .iter()
        .map(|(key, list)| format!("== {key}: {} differ\n{}", list.len(), list.iter().take(3).cloned().collect::<Vec<_>>().join("\n")))
        .collect();
    println!("{} texts compared, {asking} of them asking", cases.len());
    assert!(report.is_empty(), "{}", report.join("\n"));
}
