//! The distinctive words of a text cut to a stem (hooks/lib/stems.mjs).

use std::collections::HashSet;

use crate::js::{head16, len16, re};

const MIN_CHARS: usize = 5;
const STEM_CHARS: usize = 5;
const STOPWORDS: [&str; 19] = [
    "about", "above", "after", "again", "being", "before", "could", "every", "their", "there", "these", "those", "which", "while", "would",
    "where", "should", "other", "still",
];

fn singular(word: &str) -> String {
    let word = re!("ies$").replace(word, "y");
    re!("([^s])s$").replace(&word, "$1").into_owned()
}

fn add(found: &mut Vec<(String, String)>, written: &str, word: &str) {
    if len16(word) < MIN_CHARS || STOPWORDS.contains(&word) {
        return;
    }
    let stem = head16(&singular(word), STEM_CHARS);
    if !found.iter().any(|(known, _)| *known == stem) {
        found.push((stem, written.to_string()));
    }
}

/// Stem to the word as written, in the order first met.
pub fn stem_words(text: &str) -> Vec<(String, String)> {
    let lower = text.to_lowercase();
    let separator = re!("[-'’]");
    let mut found = Vec::new();
    for token in re!("[a-z]+(?:[-'’][a-z]+)*").find_iter(&lower).map(|m| m.as_str()) {
        add(&mut found, token, &separator.replace_all(token, ""));
        for part in separator.split(token).filter(|part| *part != token) {
            add(&mut found, part, part);
        }
    }
    found
}

pub fn stems(text: &str) -> HashSet<String> {
    stem_words(text).into_iter().map(|(stem, _)| stem).collect()
}
