//! The `tests-not-implicit` check of the dispatch gate (hooks/dispatch-tests.mjs): a brief into a Cargo workspace never
//! orders a whole suite as a routine step.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_broker::slots::cargo_scope::has_tracked_cargo;
use kit_store::tickets::gate_tokens::{TESTS, TESTS_NONE, TESTS_SIGNOFF};
use regex::Regex;

use crate::context::Dispatch;
use crate::js::{head16, re, regex, tail16, unique};

pub const TESTS_CHECK: &str = "tests-not-implicit";
const FRAMEWORK_NAME: &str = "rapid-game";
const NEGATION_REACH: usize = 60;
const NO_RUN_REACH: usize = 80;
const RUN_WORDS: &str = "(?:run|re-?run|execute|launch|start)";

static ORDERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        regex(r"(?i)\bcargo(?:\.exe)?\s+(?:test|t|nextest)\b"),
        regex(&format!(r"(?i)\b{RUN_WORDS}\s+(?:the|each|every|that|your|a|one|all|these|those)\s+(?:[\w'-]+\s+){{0,2}}(?:tests?|suites?)\b")),
        regex(&format!(r"(?i)\b{RUN_WORDS}\s+it\s+once\b")),
        regex(r"(?i)\b(?:one|a|1)\s+(?:measuring\s+|measure\s+|regression\s+|targeted\s+)?tests?\s+(?:per|for each|at each|every)\b"),
        regex(r"(?i)\bmeasuring\s+tests?\b"),
        regex(r"\b(?:N|\d+)\s+(?:tests?\s+)?passed\b"),
        regex(r"\b[Tt]ests?:\s*(?:N|\d+)\b"),
    ]
});

static WHOLE_SUITE_WORDS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        regex(&format!(r"(?i)\b{RUN_WORDS}\s+(?:the|each|every|all|these|those)?\s*(?:[\w'-]+\s+){{0,2}}(?:suites?|tests)\b")),
        regex(r"(?i)\b(?:whole|full|entire|all)\s+(?:the\s+)?(?:test\s+)?(?:suites?|tests)\b"),
        regex(r"--workspace\b"),
    ]
});

fn negated(text: &str, start: usize) -> bool {
    let clause = text[..start].rsplit(['.', ';', '\n']).next().unwrap_or("");
    re!(r"(?i)\b(?:never|don'?t|do not|must not|not|no|without|avoid|skip|forbidden|instead of)\b").is_match(&tail16(clause, NEGATION_REACH))
}

fn compile_only(text: &str, end: usize) -> bool {
    let rest = head16(&text[end..], NO_RUN_REACH);
    re!(r"--no-run\b").is_match(rest.split('\n').next().unwrap_or(""))
}

fn lowered_unique(found: Vec<String>) -> Vec<String> {
    unique(unique(found).into_iter().map(|s| s.to_lowercase()))
}

/// The ordered-run phrases.
pub fn test_run_orders(prompt: &str) -> Vec<String> {
    let found = ORDERS.iter().flat_map(|re| re.find_iter(prompt)).filter(|m| !negated(prompt, m.start()) && !compile_only(prompt, m.end()));
    lowered_unique(found.map(|m| jstext::trim(m.as_str()).to_string()).collect())
}

/// The words after `cargo test` up to the end of the command.
fn command_rest(text: &str) -> &str {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let ends = match c {
            '"' | '\'' | '`' | ';' | '|' | '&' | '\n' => true,
            '.' => chars.peek().is_none_or(|(_, next)| jstext::is_space(*next)),
            _ => false,
        };
        if ends {
            return &text[..at];
        }
    }
    text
}

/// Does a `cargo test` name one test or test file.
fn selects_one_test(rest: &str) -> bool {
    const VALUE_FLAGS: [&str; 11] = ["-p", "--package", "--features", "-F", "-j", "--jobs", "--target", "--target-dir", "--manifest-path", "--profile", "--exclude"];
    let tail = re!("[.,)]+$");
    let tokens: Vec<String> = rest.split(jstext::is_space).filter(|t| !t.is_empty()).map(|t| tail.replace(t, "").into_owned()).collect();
    let mut after_dashes = false;
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        i += 1;
        if t == "--" {
            after_dashes = true;
        } else if t == "--test" || t.starts_with("--test=") {
            return true;
        } else if VALUE_FLAGS.contains(&t) {
            i += 1;
        } else if !t.starts_with('-') && (after_dashes || re!(r"^(?:\w*_\w*|\w+::[\w:]+)$").is_match(t)) {
            return true;
        }
    }
    false
}

/// The orders that run a whole suite; a named test or test file is not one, nor a phrase that limits runs to them.
pub fn whole_suite_orders(prompt: &str) -> Vec<String> {
    let mut found = Vec::new();
    let call = re!(r"(?i)\bcargo(?:\.exe)?\s+(?:test|t|nextest)\b");
    let mut at = 0;
    while let Some(m) = call.find_at(prompt, at) {
        let rest = command_rest(&prompt[m.end()..]);
        let end = m.end() + rest.len();
        at = end;
        if negated(prompt, m.start()) || compile_only(prompt, end) || selects_one_test(rest) {
            continue;
        }
        found.push(jstext::trim(&prompt[m.start()..end]).to_string());
    }
    let limiting = re!(r"(?i)\b(?:named|targeted|specific|single|listed)\b");
    for re in WHOLE_SUITE_WORDS.iter() {
        for m in re.find_iter(prompt) {
            if !negated(prompt, m.start()) && !compile_only(prompt, m.end()) && !limiting.is_match(m.as_str()) {
                found.push(jstext::trim(m.as_str()).to_string());
            }
        }
    }
    lowered_unique(found)
}

fn quoted(orders: &[String]) -> String {
    orders.iter().take(3).map(|o| format!("\"{o}\"")).collect::<Vec<_>>().join(", ")
}

fn signoff_block(orders: &[String], footer: &str) -> String {
    [
        format!("BLOCKED: this brief orders a whole suite in a repo that uses {FRAMEWORK_NAME} ({}) with no maintainer sign-off.", quoted(orders)),
        "  RDG-D065: a targeted test (one named test or test file aimed at the change or fault in hand) needs no sign-off; a whole suite (every test of a crate, a batch across crates, the workspace, the demo's full set) never runs without his approval.".to_string(),
        "  [tests: troubleshoot <fault>] and [tests: periodic batch] are not a sign-off here. What the change touched is tested before its commit (KIT-D195): name the test or test file that covers it (`cargo test -p <crate> --test <file>`).".to_string(),
        String::new(),
        "Fix: order the named tests that cover the change or, once he has said yes to a whole suite in a questionnaire or in his own words, add:".to_string(),
        format!("  {}", TESTS_SIGNOFF.form),
        String::new(),
        footer.to_string(),
    ]
    .join("\n")
}

pub fn tests_block(call: &Dispatch, footer: &str) -> Option<String> {
    let brief = call.prompt;
    if TESTS_SIGNOFF.is_in(brief) || test_run_orders(brief).is_empty() {
        return None;
    }
    let target = call.target_root();
    if !has_tracked_cargo(&target, call.env) {
        return None;
    }
    let whole = whole_suite_orders(brief);
    if call.frameworks(&target).iter().any(|f| f.name.as_deref() == Some(FRAMEWORK_NAME)) {
        return (!whole.is_empty()).then(|| signoff_block(&whole, footer));
    }
    let reason_given = TESTS.is_in(brief) || (TESTS_NONE.is_in(brief) && re!(r"(?i)\bcargo(?:\.exe)?\s+check\b").is_match(brief));
    if whole.is_empty() || reason_given {
        return None;
    }
    Some(
        [
            format!("BLOCKED: this brief orders a whole suite as a routine step ({}).", quoted(&whole)),
            "  KIT-D195: anything a change touched is tested before its commit, never with the full suite. A targeted test (one named test or test file aimed at the change or fault in hand) needs no tag; a whole suite (every test of a crate, a batch across crates, the workspace) never runs at a commit or a push, and never without his approval.".to_string(),
            "  Default: order the named tests that cover the change; the full suite is the daily run on a quiet machine.".to_string(),
            String::new(),
            "Fix: order the named test (`cargo test -p <crate> --test <file>`), or name why a whole-suite run is wanted with one tag:".to_string(),
            format!("  {}", TESTS.form),
            "  [tests: periodic batch]   the coordinator's own batch run".to_string(),
            format!("  {}             no run; the brief names `cargo check` as the verification", TESTS_NONE.form),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
