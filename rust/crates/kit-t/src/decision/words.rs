//! The words that say what a decision is about (scripts/t-decide-terms.mjs): without function words, words any work has, and,
//! in a store of enough decisions, words many of its titles hold. A word is compared in its singular.

use std::collections::{HashMap, HashSet};

use crate::pattern::pattern;

pub type Words = HashSet<String>;

/// A word in more than this share of the titles says nothing about one of them.
const COMMON_SHARE: f64 = 0.15;
const TITLES_FOR_COMMON: usize = 20;
const SHORT: usize = 2;

const FUNCTION_WORDS: &str = "the and for are but not with from that this these those into onto over under about after before \
    until while when where which what who whom whose how why can could should would will shall may might must does did has have had \
    was were been being than then them they their there here its our your his her she him you any all each every both either \
    other another such only own same also just very more most less least per via one two three never always";
const GENERIC_WORDS: &str = "build builds built building plan plans planned first start starts started starting step steps \
    make makes made use uses used using work works working new old own way ways thing things rule rules ruling decision \
    decisions every owed unbuilt later now next last";

fn is_in(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|known| known == word)
}

fn singular(word: &str) -> &str {
    word.strip_suffix('s').filter(|cut| cut.len() > SHORT && !cut.ends_with('s')).unwrap_or(word)
}

fn words(text: &str) -> Words {
    let text = text.to_lowercase();
    let found = pattern!(r"[a-z][a-z\d]*").find_iter(&text).map(|word| word.as_str());
    found.filter(|word| word.len() > SHORT && !is_in(FUNCTION_WORDS, word)).map(|word| singular(word).to_string()).collect()
}

/// The subject words of a text, without the store's `common` ones.
pub fn subject(text: &str, common: &Words) -> Words {
    words(text).into_iter().filter(|word| !is_in(GENERIC_WORDS, word) && !common.contains(word)).collect()
}

/// The words many of the titles hold; none for a small store.
pub fn common(titles: &[String]) -> Words {
    if titles.len() < TITLES_FOR_COMMON {
        return Words::new();
    }
    let mut held: HashMap<String, usize> = HashMap::new();
    for word in titles.iter().flat_map(|title| words(title)) {
        *held.entry(word).or_default() += 1;
    }
    held.into_iter().filter(|(_, count)| *count as f64 / titles.len() as f64 > COMMON_SHARE).map(|(word, _)| word).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(words: Words) -> Vec<String> {
        let mut words: Vec<String> = words.into_iter().collect();
        words.sort();
        words
    }

    #[test]
    fn a_subject_is_what_neither_grammar_nor_any_work_says() {
        assert_eq!(listed(subject("The first Builds of the glass roads, and bus rules for 2 roads", &Words::new())), ["bus", "glass", "road"]);
    }

    #[test]
    fn a_word_many_titles_hold_is_common_in_a_store_of_enough() {
        let titles = |count: usize| (0..count).map(|at| if at < 4 { format!("road no{at}") } else { format!("wall no{at}x") }).collect::<Vec<_>>();
        assert!(common(&titles(TITLES_FOR_COMMON - 1)).is_empty());
        assert_eq!(listed(common(&titles(TITLES_FOR_COMMON))), ["road", "wall"]);
    }
}
