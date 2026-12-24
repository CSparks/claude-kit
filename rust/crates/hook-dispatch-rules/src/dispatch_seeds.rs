//! The `seeds-for-critique` check of the dispatch gate (hooks/dispatch-seeds.mjs).

use std::sync::LazyLock;

use kit_store::tickets::gate_tokens::NOT_PROCEDURAL;
use regex::Regex;

use crate::context::Dispatch;
use crate::js::{re, regex};

pub const SEEDS_CHECK: &str = "seeds-for-critique";
pub const MIN_SEEDS: u64 = 12;
const LOOKS: &str = "looks?|appearance|visuals?|screenshots?|captures?|renders?|views?|shots?|art|quality";
const NUMBER_WORDS: [(&str, u64); 9] =
    [("dozen", 12), ("twelve", 12), ("fourteen", 14), ("sixteen", 16), ("twenty", 20), ("thirty", 30), ("forty", 40), ("fifty", 50), ("hundred", 100)];

static CRITIQUE: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"(?i)\bcritiqu\w+|\bcritic\b|\bvisual[- ]review\w*|\bfor review\b|\b(?:review|judge|assess|evaluate)\w*\b[^.\n]{{0,60}}\b(?:{LOOKS})\b|\b(?:screenshots?|captures?|renders?)\b[^.\n]{{0,60}}\b(?:review|critique|judge|assess)\w*"
    ))
});
static COUNT: LazyLock<Regex> = LazyLock::new(|| {
    let words = NUMBER_WORDS.map(|(word, _)| word).join("|");
    regex(&format!(r"(?i)\b(\d+|{words})\s+(?:(?:different|distinct|random|varied)\s+)?(?:seeds?|variants?|samples?)\b"))
});

fn to_count(word: &str) -> u64 {
    if word.bytes().all(|b| b.is_ascii_digit()) {
        return word.parse().unwrap_or(u64::MAX);
    }
    let lower = word.to_lowercase();
    NUMBER_WORDS.iter().find(|(w, _)| *w == lower).map_or(0, |(_, n)| *n)
}

/// How many seeds the brief names: the largest count, range width or list length; `u64::MAX` for a named spread.
pub fn seeds_named(prompt: &str) -> u64 {
    let spread = re!(r"(?i)\b(?:every|all|each)\s+seeds?\b|\bseeds?\b[^.\n]{0,40}\b(?:spread|sweep|census|range)\b|\b(?:spread|sweep|census)\b[^.\n]{0,40}\bseeds?\b|\bseed (?:spread|sweep|census)\b");
    if spread.is_match(prompt) {
        return u64::MAX;
    }
    let range = re!(r"(?i)\bseeds?\s*[:=]?\s*(\d+)\s*(?:-|–|\.\.|to|through)\s*(\d+)");
    let list = re!(r"(?i)\bseeds?\s*[:=]?\s*((?:\d+\s*,\s*)+\d+)");
    let counts = COUNT.captures_iter(prompt).map(|c| to_count(&c[1]));
    let widths = range.captures_iter(prompt).map(|c| to_count(&c[2]).abs_diff(to_count(&c[1])).saturating_add(1));
    let lengths = list.captures_iter(prompt).map(|c| c[1].split(',').count() as u64);
    counts.chain(widths).chain(lengths).max().unwrap_or(0)
}

pub fn procedural(prompt: &str) -> bool {
    re!(r"(?i)\b(?:procedural(?:ly)?|generated|generator|generative|seeds?|seeded)\b").is_match(prompt)
}

/// A sentence orders a critique of looks; one about code or cost counts only with a plain critique.
pub fn critique_order(prompt: &str) -> bool {
    let code = re!(r"(?i)\b(?:code|diffs?|patch(?:es)?|commits?|crates?|modules?|functions?|implementation|schedul\w*|performance|latency|cpu|gpu|frame[- ]?times?|cache|threads?|rescan\w*|refactor\w*|bugs?)\b");
    let plain = re!(r"(?i)\bcritiqu\w+|\bcritic\b|\bvisual[- ]review\w*|\bscreenshots?\b");
    prompt.split(['.', '\n']).filter(|s| plain.is_match(s) || !code.is_match(s)).any(|s| CRITIQUE.is_match(s))
}

pub fn seeds_block(call: &Dispatch, footer: &str) -> Option<String> {
    let text = call.prompt;
    if NOT_PROCEDURAL.is_in(text) || !procedural(text) {
        return None;
    }
    let asset = re!(r"(?i)\b(?:assets?|props?|models?|mesh(?:es)?|buildings?|houses?|cottages?|trees?|plants?|rocks?|vehicles?|cars?|lamps?|fences?|hedges?|furniture|textures?|terrain|characters?|creatures?|streets?|roads?|towns?|cit(?:y|ies)|worlds?|levels?)\b");
    let reviewer = re!(r"(?i)(?:^|:)visual-reviewer$").is_match(call.agent_type());
    let named = seeds_named(text);
    if !(reviewer || (critique_order(text) && asset.is_match(text))) || named >= MIN_SEEDS {
        return None;
    }
    Some(
        [
            format!("BLOCKED: this brief sends a procedural asset for critique with fewer than {MIN_SEEDS} seeds named ({named} found)."),
            "  One seed shows one output of the generator, never the generator.".to_string(),
            format!("Fix: name at least {MIN_SEEDS} seeds or the spread they cover, e.g. \"critique on seeds 0-11\" or \"every seed of the census\"."),
            "A hand-made or fixed asset instead carries [not-procedural: <why>].".to_string(),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
