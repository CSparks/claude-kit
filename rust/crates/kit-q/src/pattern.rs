//! A compiled search pattern. One that looks around or back runs on the backtracking engine, any other in linear time.

use crate::js_pattern::{translate, Options, Refused};

#[derive(Clone, Debug)]
pub enum Pattern {
    Linear(regex::Regex),
    Backtracking(Box<fancy_regex::Regex>),
}

/// The pattern took more steps than a search may cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exhausted;

const SIZE_LIMIT: usize = 1 << 28;
const STEP_LIMIT: usize = 20_000_000;

/// `text` as a pattern that matches exactly it.
pub fn escaped(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if r".*+?^${}()|[]\".contains(c) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// `source` that matches only at word edges.
pub fn whole_words(source: &str) -> String {
    format!(r"\b(?:{source})\b")
}

impl Pattern {
    pub fn new(source: &str, options: Options) -> Result<Pattern, Refused> {
        let translated = translate(source, options)?;
        if !translated.looks {
            return regex::RegexBuilder::new(&translated.source)
                .case_insensitive(options.ignore_case)
                .size_limit(SIZE_LIMIT)
                .dfa_size_limit(SIZE_LIMIT)
                .build()
                .map(Pattern::Linear)
                .map_err(|_| Refused::Beyond);
        }
        let flags = if options.ignore_case { "(?i)" } else { "" };
        fancy_regex::RegexBuilder::new(&format!("{flags}{}", translated.source))
            .backtrack_limit(STEP_LIMIT)
            .delegate_size_limit(SIZE_LIMIT)
            .build()
            .map(|found| Pattern::Backtracking(Box::new(found)))
            .map_err(|_| Refused::Beyond)
    }

    pub fn is_match(&self, text: &str) -> Result<bool, Exhausted> {
        match self {
            Pattern::Linear(found) => Ok(found.is_match(text)),
            Pattern::Backtracking(found) => found.is_match(text).map_err(|_| Exhausted),
        }
    }

    /// Calls `seen` with the start and end of each match that is not empty, until it answers true: then so does this.
    pub fn any(&self, text: &str, mut seen: impl FnMut(usize, usize) -> bool) -> Result<bool, Exhausted> {
        match self {
            Pattern::Linear(found) => Ok(found.find_iter(text).any(|m| m.start() < m.end() && seen(m.start(), m.end()))),
            Pattern::Backtracking(found) => {
                for m in found.find_iter(text) {
                    let m = m.map_err(|_| Exhausted)?;
                    if m.start() < m.end() && seen(m.start(), m.end()) {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    /// The matches that are not empty.
    pub fn spans(&self, text: &str) -> Result<Vec<(usize, usize)>, Exhausted> {
        let mut all = Vec::new();
        self.any(text, |start, end| {
            all.push((start, end));
            false
        })?;
        Ok(all)
    }
}
