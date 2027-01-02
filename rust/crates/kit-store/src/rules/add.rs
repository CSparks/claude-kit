//! The one way a rule comes into the register. It is looked up or shown with its act unless tier 1 is asked for, and tier 1
//! takes no more than [`TIER_1_CHARS`]. A rule that repeats one is refused with the one it repeats.

use std::collections::BTreeSet;
use std::fs;

use super::render::{in_contract, sync, tier_1_chars, TIER_1_CHARS};
use super::topics::path;
use super::{at, read_topics, Register, Rule, REGISTER};

const LINE_CHARS: usize = 200;
/// Letters that tell one word from another here, so `build` and `builds` are one.
const STEM: usize = 5;
/// Two rules are one when this share of the words of the shorter is in the other.
const SAME_SHARE: f64 = 0.7;
const PLAIN_WORDS: [&str; 24] = [
    "the", "and", "for", "with", "that", "this", "from", "into", "never", "every", "each", "before", "after", "what", "when", "which", "only", "not", "are", "was", "his", "him", "its", "one",
];

fn stems(line: &str) -> BTreeSet<String> {
    let lower = line.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric()).filter(|word| word.len() > 2 && !PLAIN_WORDS.contains(word));
    words.map(|word| word.chars().take(STEM).collect()).collect()
}

/// The share of the words of the shorter line that the other holds too.
pub fn likeness(a: &str, b: &str) -> f64 {
    let (a, b) = (stems(a), stems(b));
    let fewest = a.len().min(b.len());
    if fewest == 0 { 0.0 } else { a.intersection(&b).count() as f64 / fewest as f64 }
}

/// The rule of the register that `line` says again.
pub fn repeated<'a>(register: &'a Register, line: &str, apart: &[String]) -> Option<&'a Rule> {
    let of = |rule: &Rule| likeness(&rule.line, line);
    let near = register.rules.iter().filter(|rule| !apart.contains(&rule.id) && of(rule) >= SAME_SHARE);
    near.max_by(|a, b| of(a).total_cmp(&of(b)))
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !id.starts_with('-')
}

/// The register with `rule` after the last one of its topic.
pub fn with_rule(kit_root: &str, register: &Register, rule: &Rule, apart: &[String]) -> Result<Register, String> {
    if !is_id(&rule.id) {
        return Err(format!("'{}' is no id: lower-case words with hyphens", rule.id));
    }
    if register.rules.iter().any(|one| one.id == rule.id) {
        return Err(format!("there is a rule '{}' already", rule.id));
    }
    let length = rule.line.chars().count();
    if length > LINE_CHARS || rule.line.contains(['\n', '\t']) {
        return Err(format!("the rule is one line of at most {LINE_CHARS} characters and this has {length}: say what to do, and put the rest in --file"));
    }
    let Some(last) = register.rules.iter().rposition(|one| one.topic == rule.topic) else {
        return Err(format!("no topic '{}'; there are {}", rule.topic, register.topics().join(", ")));
    };
    if let Some(same) = repeated(register, &rule.line, apart) {
        return Err(format!("it repeats '{}' ({}): {}\n  Change that row, or add --not-dup {} when it is another rule.", same.id, same.topic, same.line, same.id));
    }
    let mut next = register.clone();
    next.rules.insert(last + 1, rule.clone());
    let topics = read_topics(kit_root, register)?;
    let (before, after) = (tier_1_chars(register, &topics), tier_1_chars(&next, &topics));
    if rule.tier == 1 && after > TIER_1_CHARS {
        let held: Vec<&str> = register.rules.iter().filter(|one| one.tier == 1 && in_contract(one) == in_contract(rule)).map(|one| one.id.as_str()).collect();
        return Err(format!(
            "tier 1 holds {before} of {TIER_1_CHARS} characters and would hold {after}: leave --tier out, or move one of these down first: {}",
            held.join(", ")
        ));
    }
    Ok(next)
}

/// Puts the rule in and makes the files that carry it new. Gives the files written.
pub fn add(kit_root: &str, rule: &Rule, full: Option<&str>, apart: &[String]) -> Result<Vec<String>, String> {
    let register = with_rule(kit_root, &Register::read(kit_root)?, rule, apart)?;
    let mut written = vec![REGISTER.to_string()];
    if let Some(full) = full.map(str::trim).filter(|full| !full.is_empty()) {
        let topic = path(kit_root, &rule.topic);
        let held = fs::read_to_string(&topic).map_err(|error| format!("{topic}: {error}"))?;
        fs::write(&topic, format!("{}\n\n## {}\n{full}\n", held.trim_end(), rule.id)).map_err(|error| format!("{topic}: {error}"))?;
        written.push(format!("{}/{}.md", super::TOPICS, rule.topic));
    }
    fs::write(at(kit_root, REGISTER), register.text()).map_err(|error| format!("{REGISTER}: {error}"))?;
    written.extend(sync(kit_root, &register)?);
    Ok(written)
}
