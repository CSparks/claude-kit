//! Text that offers the maintainer a wait over `WAIT_MAX_SECONDS` to accept (hooks/lib/wait-offer.mjs): a duration in
//! the same sentence as a cue to accept or keep it. A sentence that cuts the duration down offers nothing.

use crate::js::pattern;
use kit_store::tickets::gate_tokens::WAIT_CHECKED;

use crate::question_text::sentences;

pub const WAIT_MAX_SECONDS: u32 = 60;
const SECONDS_PER_MINUTE: f64 = 60.0;
const SECONDS_PER_HOUR: f64 = 3600.0;
const HALF: f64 = 0.5;

const WORD_NUMBERS: [(&str, f64); 23] = [
    ("a", 1.0), ("an", 1.0), ("one", 1.0), ("two", 2.0), ("three", 3.0), ("four", 4.0), ("five", 5.0), ("six", 6.0),
    ("seven", 7.0), ("eight", 8.0), ("nine", 9.0), ("ten", 10.0), ("eleven", 11.0), ("twelve", 12.0), ("fifteen", 15.0),
    ("twenty", 20.0), ("thirty", 30.0), ("forty", 40.0), ("fifty", 50.0), ("sixty", 60.0), ("couple", 2.0), ("few", 3.0),
    ("several", 3.0),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub seconds: f64,
    pub phrase: String,
    /// The sentence, its spaces collapsed.
    pub unit: String,
}

fn word_number(word: &str) -> Option<f64> {
    let word = word.to_ascii_lowercase();
    WORD_NUMBERS.iter().find(|(name, _)| *name == word).map(|(_, value)| *value)
}

fn unit_seconds(unit: &str) -> f64 {
    match unit.to_ascii_lowercase().as_str() {
        unit if unit.starts_with('h') => SECONDS_PER_HOUR,
        unit if unit.starts_with('m') => SECONDS_PER_MINUTE,
        _ => 1.0,
    }
}

fn durations(text: &str) -> Vec<(f64, String)> {
    let mut found = Vec::new();
    for m in pattern!(r"(?i)(?-u:\b)([0-9]+)\s?m\s?([0-9]+)\s?s(?-u:\b)").captures_iter(text) {
        let number = |at: usize| m[at].parse::<f64>().unwrap_or(0.0);
        found.push((number(1) * SECONDS_PER_MINUTE + number(2), m[0].to_string()));
    }
    let quantity = pattern!(
        r"(?i)(?-u:\b)(?P<number>[0-9]+(?:\.[0-9]+)?|a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|fifty|sixty|couple|few|several)(?:\s+of)?(?P<lead>\s+and\s+a\s+half)?[\s-]*(?P<unit>seconds?|secs?|minutes?|mins?|hours?|hrs?|s|h)(?-u:\b)(?P<tail>\s+and\s+a\s+half)?"
    );
    for m in quantity.captures_iter(text) {
        let (number, unit) = (&m["number"], &m["unit"]);
        let digits = number.starts_with(|c: char| c.is_ascii_digit());
        // A bare `s` or `h` follows digits only.
        if unit.len() == 1 && !digits {
            continue;
        }
        let count = if digits { number.parse().ok() } else { word_number(number) };
        let half = if m.name("lead").is_some() || m.name("tail").is_some() { HALF } else { 0.0 };
        found.push(((count.unwrap_or(0.0) + half) * unit_seconds(unit), m[0].trim().to_string()));
    }
    found.retain(|(seconds, _)| *seconds > f64::from(WAIT_MAX_SECONDS));
    found
}

fn offers_in(unit: &str) -> Vec<Offer> {
    let accepts = pattern!(
        r"(?i)(?-u:\b)(?:accept\w*|keep\w*|kept|live[sd]? with|living with|tolerat\w*|put(?:s|ting)? up with|settle[sd]? for|stay\w*|leave\w*|left|as[- ]is|unchanged|ship\w* with|okay|ok|fine with|acceptable|absorb\w*|endure|bear with|wait\w*)(?-u:\b)"
    );
    let cuts = pattern!(r"(?i)(?-u:\b)(?:cut\w*|reduc\w*|shorten\w*|shrink\w*|speed\w*|eliminat\w*|remov\w*|avoid\w*|under|below|within|less than|down to)(?-u:\b)");
    if !accepts.is_match(unit) || cuts.is_match(unit) {
        return Vec::new();
    }
    let flat = unit.split_whitespace().collect::<Vec<_>>().join(" ");
    durations(unit).into_iter().map(|(seconds, phrase)| Offer { seconds, phrase, unit: flat.clone() }).collect()
}

pub fn strip_wait_checked(text: &str) -> String {
    WAIT_CHECKED.regex().map_or_else(|| text.to_string(), |tag| tag.replace_all(text, " ").into_owned())
}

pub fn has_wait_checked(text: &str) -> bool {
    WAIT_CHECKED.is_in(text)
}

/// The offers in the sentences of `text`.
pub fn wait_offers(text: &str) -> Vec<Offer> {
    sentences(&strip_wait_checked(text), true, true).into_iter().flat_map(offers_in).collect()
}

/// The offers in one option, its label and description read as one sentence.
pub fn option_wait_offers(label: &str, description: &str) -> Vec<Offer> {
    offers_in(&strip_wait_checked(&format!("{label} — {description}")))
}
