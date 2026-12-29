//! The literals every matching line has to hold, which narrow the files the index hands over. A prefilter may only ever add
//! candidates, never drop a true match.

use crate::flags::Flags;
use crate::text::words;

/// The shortest text the trigram table can look up.
pub const MIN_LITERAL: usize = 3;
/// Stands where a pattern has no literal character.
const GAP: char = '\0';

/// The alternatives of a pattern at its top level, with groups, classes and escapes blanked.
fn branches(text: &str) -> Vec<Vec<char>> {
    let mut all = Vec::new();
    let mut depth = 0u32;
    let mut current = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                current.extend([GAP, GAP]);
                chars.next();
            }
            '(' | '[' => {
                depth += 1;
                current.push(GAP);
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                current.push(GAP);
            }
            '|' if depth == 0 => all.push(std::mem::take(&mut current)),
            _ => current.push(if depth > 0 { GAP } else { c }),
        }
    }
    all.push(current);
    all
}

/// The longest run of word characters none of which a quantifier may drop; the first of several.
fn longest_run(branch: &[char]) -> String {
    let mut best = String::new();
    let mut run = String::new();
    for (i, c) in branch.iter().enumerate() {
        let quantified = matches!(branch.get(i + 1), Some('?' | '*' | '{'));
        if (c.is_ascii_alphanumeric() || *c == '_') && !quantified {
            run.push(*c);
        } else {
            run.clear();
        }
        if run.len() > best.len() {
            best.clone_from(&run);
        }
    }
    best
}

fn phrase(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

/// The full-text query for the files that can hold `text`, or none when nothing narrows them.
pub fn expression(text: &str, flags: &Flags) -> Option<String> {
    let units = |term: &str| crate::text::units(term);
    if flags.fuzzy && !flags.regex {
        let terms: Vec<String> = words(text).filter(|term| units(term) >= MIN_LITERAL).map(phrase).collect();
        return (!terms.is_empty()).then(|| terms.join(" AND "));
    }
    if !flags.regex {
        return (units(text) >= MIN_LITERAL && !text.contains('\n')).then(|| phrase(text));
    }
    let runs: Vec<String> = branches(text).iter().map(|branch| longest_run(branch)).collect();
    runs.iter().all(|run| run.len() >= MIN_LITERAL).then(|| runs.iter().map(|run| phrase(run)).collect::<Vec<_>>().join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str, regex: bool) -> Option<String> {
        expression(text, &Flags { regex, ..Flags::new() })
    }

    #[test]
    fn only_what_every_match_holds_narrows_the_files() {
        assert_eq!(of("ab", false), None);
        assert_eq!(of("a\"bc", false).unwrap(), "\"a\"\"bc\"");
        assert_eq!(of("fn build_(x|y)long|other", true).unwrap(), "\"build_\" OR \"other\"");
        assert_eq!(of("abcd?", true).unwrap(), "\"abc\"");
        assert_eq!(of("alpha|be", true), None);
        assert_eq!(of(r"\bfoo", true).unwrap(), "\"foo\"");
    }
}
