//! The `readonly-orders` check of the dispatch gate (hooks/dispatch-readonly-orders.mjs): a brief that orders a run or
//! a file write for an agent that can do neither.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

use crate::js::{re, regex, tail16, unique};

pub const READONLY_ORDERS_CHECK: &str = "readonly-orders";

const NO_RUN_TYPES: [&str; 4] = ["analyst", "analyst-max", "researcher", "code-reviewer"];
const WRITER_TYPES: &str = "implementer or perf-tuner";
const NEGATION_REACH: usize = 60;
const ORDERS_SHOWN: usize = 4;
const RUN_WORDS: &str = "(?:run|re-?run|execute|launch)";
const CLAUSE_END: [char; 3] = ['.', ';', '\n'];

/// A pattern with whether a word character, quote or hyphen right before it disqualifies the match.
struct Order {
    pattern: Regex,
    store_verb: bool,
}

fn order(source: &str, store_verb: bool) -> Order {
    Order { pattern: regex(&format!("(?i){source}")), store_verb }
}

static ORDERS: LazyLock<Vec<Order>> = LazyLock::new(|| {
    vec![
        order(r"\bcargo(?:\.exe)?\s+(?:build|run|test|check|nextest|bench|clippy|doc|t|b|r)s?\b", false),
        order(r"\bbuilds\s+(?:--run|--result|--wait)\b", false),
        order(r"\brestore-tree\b", false),
        order(&format!(r"\b{RUN_WORDS}\s+(?:the|each|every|that|your|a|one|all|these|those)\s+(?:[\w'-]+\s+){{0,2}}(?:tests?|suites?|probes?|builds?)\b"), false),
        order(r"\bnpm\s+(?:run\s+)?test\b", false),
        order(r"\bnode\s+\S+\.test\.mjs\b", false),
    ]
});

static WRITE_ORDERS: LazyLock<Vec<Order>> = LazyLock::new(|| {
    let file_noun = "(?:report|file|findings|analysis|diagnosis|summary|notes?|document)s?";
    let write_word = r"\b(?:write|save|dump|create|store|put)\b";
    vec![
        order(r"t\s+(?:note|notes|new|decide|status|move|triage|session|uat)\b", true),
        order(r"\bt\.mjs\s+(?:note|notes|new|decide|status|move|triage|session)\b", false),
        order(r"cap\s+(?:bug|feature|note|request|decision|ruling|idea|topic|question|task)\b", true),
        order(&format!(r#"{write_word}\s+(?:the|your|a|an|this|that|its|all)?\s*(?:[\w'-]+\s+){{0,3}}{file_noun}\b[^.\n]{{0,40}}?\b(?:to|into|in|at|as)\s+[`"']?[\w./\\~:-]+"#), false),
        order(&format!(r"{write_word}[^.\n]{{0,60}}?[\w./\\-]+\.(?:md|txt|json|jsonl|csv|html)\b"), false),
        order(r"\b(?:write|create|save)\s+(?:a|the|your)\s+(?:[\w'-]+\s+){0,2}(?:file|report file)\b", false),
    ]
});

static EVIDENCE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\b(?:the (?:coordinator|orchestrator|main thread)|another agent|a writer)\s+(?:will\s+|already\s+|then\s+)?(?:files?|writes?|saves?|records?)\b",
        r"\bevidence\b",
        r"\bfor reference\b",
        r"\b(?:already|previously|earlier)\s+(?:ran|run)\b|\b(?:was|were|has been|have been|is being|are being)\s+run\b",
        r"\b(?:run|runs|ran)\s+by\s+(?:another|someone|the (?:coordinator|orchestrator|implementer|perf-tuner|main thread|maintainer))\b",
        r"\b(?:another agent|the (?:coordinator|orchestrator|implementer|perf-tuner|main thread|maintainer)|a writer)\s+(?:will\s+|already\s+|then\s+)?(?:run|runs|ran|has run)\b",
    ]
    .iter()
    .map(|source| regex(&format!("(?i){source}")))
    .collect()
});

/// A command that is the subject of a describing verb says what it does.
fn described(rest: &str, before: &str) -> bool {
    let described = re!(r"(?i)^(?:\s+-{1,2}[\w-]+(?:[= ][^\s-][^\s.,;]*)?)*\s+(?:builds|compiles|runs|produces|prints|writes|makes|creates|emits|outputs|generates|bakes|packs|loads|starts|launches|opens|puts|turns|takes|reads|ships|links|does)\b");
    described.is_match(rest)
        && !re!(r"(?i)\b(?:run|re-?run|execute|launch)\s*$").is_match(before)
        && !re!(r"(?i)\b(?:check|confirm|verify|ensure|make sure|see (?:if|whether)|test (?:that|whether)|prove)\b").is_match(before)
}

/// A command that follows a naming copula is an identifier, unless the subject is the work itself.
fn named(before: &str) -> bool {
    let subject = re!(r#"(?i)(\w+)\s+(?:is|are|was|were|means|called|named)\s+[`"']?$"#).captures(before);
    subject.is_some_and(|s| !re!(r"(?i)^(?:task|job|step|next|goal|ask|order|orders|instruction|instructions|assignment|request|action|command|plan|todo)$").is_match(&s[1]))
}

fn ordered(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].rsplit(CLAUSE_END).next().unwrap_or("");
    let after = text[end..].split(CLAUSE_END).next().unwrap_or("");
    let clause = format!("{before}{}{after}", &text[start..end]);
    let negation = re!(r"(?i)\b(?:never|don'?t|do not|must not|cannot|can'?t|not|no|without|avoid|skip|instead of|rather than)\b");
    !negation.is_match(&tail16(before, NEGATION_REACH))
        && !EVIDENCE.iter().any(|e| e.is_match(&clause))
        && !described(&text[end..], before)
        && !named(before)
}

fn after_word(text: &str, start: usize) -> bool {
    text[..start].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '’' | '-'))
}

fn ordered_in(prompt: &str, orders: &[Order]) -> Vec<String> {
    let text = re!(r"(?m)^[ \t]*>[^\n\r]*").replace_all(prompt, " ");
    let mut found = Vec::new();
    for o in orders {
        let mut at = 0;
        while let Some(m) = o.pattern.find_at(&text, at) {
            // A store verb glued to a word is no match; the search goes on inside it.
            if o.store_verb && after_word(&text, m.start()) {
                at = m.start() + 1;
                continue;
            }
            if ordered(&text, m.start(), m.end()) {
                found.push(jstext::trim(m.as_str()).to_lowercase());
            }
            at = m.end();
        }
    }
    unique(found)
}

/// The ordered run commands.
pub fn read_only_orders(prompt: &str) -> Vec<String> {
    ordered_in(prompt, &ORDERS)
}

/// The ordered file writes and store verbs.
pub fn read_only_write_orders(prompt: &str) -> Vec<String> {
    ordered_in(prompt, &WRITE_ORDERS)
}

pub fn no_run_type(kind: &str) -> bool {
    NO_RUN_TYPES.contains(&jstext::trim(kind.rsplit(':').next().unwrap_or("")).to_lowercase().as_str())
}

pub fn read_only_orders_block(kind: &str, prompt: &str, footer: &str) -> Option<String> {
    if !no_run_type(kind) {
        return None;
    }
    let orders = read_only_orders(prompt);
    let writes = read_only_write_orders(prompt);
    if orders.is_empty() && writes.is_empty() {
        return None;
    }
    let name = jstext::trim(kind);
    let quoted = |list: &[String]| list.iter().take(ORDERS_SHOWN).map(|o| format!("\"{o}\"")).collect::<Vec<_>>().join(", ");
    let mut lines = Vec::new();
    if !orders.is_empty() {
        lines.extend([
            format!("BLOCKED: this brief orders {} for {name}, an agent that cannot run them (KIT-T1488).", quoted(&orders)),
            format!("  {name} carries no build tool by its own limits: it never runs cargo, builds, tests or restore-tree, refuses the order and returns a report"),
            "  built on inference alone, so the dispatch is wasted.".to_string(),
            String::new(),
            format!("Fix: dispatch a writer-capable type that can run them ({WRITER_TYPES}), adding [read-only: <reason>] when it changes no source; or drop the"),
            format!("  orders and brief {name} on what it can read (cite the run output as evidence, or say the coordinator or another agent runs the command)."),
            String::new(),
        ]);
    }
    if !writes.is_empty() {
        lines.extend([
            format!("BLOCKED: this brief orders {} for {name}, an agent that cannot write a file or run a store verb (KIT-T2123).", quoted(&writes)),
            format!("  {name} has no Write tool and runs no t or cap verb: it refuses the order and the report comes back in its reply, so the order wastes the dispatch."),
            String::new(),
            format!("Fix: say in the brief that the orchestrator files the report: {name} returns the whole report as its final reply and the orchestrator writes the"),
            "  file and runs t note, t new or cap itself; or dispatch a writer-capable type (implementer or perf-tuner) when the agent must write.".to_string(),
            String::new(),
        ]);
    }
    lines.push(footer.to_string());
    Some(lines.join("\n"))
}
