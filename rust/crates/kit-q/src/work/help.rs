//! The usage of `q`, whole or for one verb (scripts/q-help.mjs).

use kit_base::jstext::is_space;

/// Every verb with its words and options.
pub const SURFACE: &str = include_str!("surface.txt");
/// A line set in further than a verb belongs to the verb above it.
const CONTINUED_FROM: usize = 3;

/// The lines about one verb, the whole usage for a word that is none.
pub fn of(verb: &str) -> String {
    let lines: Vec<&str> = SURFACE.lines().collect();
    let is_entry = |line: &&str| line.strip_prefix("  ").and_then(|line| line.strip_prefix(verb)).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
    let Some(at) = lines.iter().position(|line| is_entry(line)) else { return SURFACE.to_string() };
    let is_more = |line: &&&str| line.chars().take_while(|c| is_space(*c)).count() >= CONTINUED_FROM && !line.trim().is_empty();
    let more = lines[at + 1..].iter().take_while(is_more).count();
    lines[at..=at + more].iter().map(|line| format!("{line}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verb_is_told_with_the_lines_under_it() {
        assert_eq!(of("topics").lines().count(), 1);
        assert_eq!(of("recent").lines().count(), 3);
        assert_eq!(of("nothing"), SURFACE);
    }
}
