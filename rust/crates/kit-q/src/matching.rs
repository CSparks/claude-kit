//! What a search text matches: lines, parts of lines, or spans of a whole file.

use crate::flags::Flags;
use crate::js_pattern::{Options, Refused};
use crate::multiline::{spans, Span};
use crate::pattern::{escaped, whole_words, Exhausted, Pattern};
use crate::text::{split_lines, words};
use crate::Stop;

/// The hits in one file.
#[derive(Clone, Debug, Default)]
pub struct FileHits {
    pub path: String,
    pub text: String,
    /// The lines hit, counted from zero.
    pub hits: Vec<usize>,
    /// How many of them hold a match that does not start inside a longer name.
    pub whole: usize,
    pub spans: Vec<Span>,
    /// False for a file that holds a definition of the name searched for: it is shown first.
    pub plain_use: bool,
}

pub enum Matcher {
    /// Every one of these lowercased terms, anywhere on the line.
    Terms(Vec<String>),
    Line { pattern: Pattern, start: Option<Pattern> },
    File(Pattern),
}

/// The pattern text of a search: the text itself unless it is a pattern already.
fn source_of(text: &str, flags: &Flags) -> String {
    if flags.regex { text.to_string() } else { escaped(text) }
}

/// `None` for a text that is no pattern in JavaScript either.
fn compiled(source: &str, options: Options) -> Result<Option<Pattern>, Stop> {
    match Pattern::new(source, options) {
        Ok(pattern) => Ok(Some(pattern)),
        Err(Refused::Invalid) => Ok(None),
        Err(Refused::Beyond) => Err(Stop::HandOver),
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Does a match on the line start outside a longer name: `ring::` in `crate::ring::`, not in `String::new`.
fn has_whole_hit(line: &str, start: &Pattern) -> Result<bool, Exhausted> {
    let bytes = line.as_bytes();
    start.any(line, |from, _| !is_word(bytes[from]) || from == 0 || !is_word(bytes[from - 1]))
}

impl Matcher {
    /// `None` when the pattern does not compile.
    pub fn new(text: &str, flags: &Flags) -> Result<Option<Matcher>, Stop> {
        let source = source_of(text, flags);
        let bounded = if flags.word { whole_words(&source) } else { source.clone() };
        if flags.multiline {
            return Ok(compiled(&bounded, Options { ignore_case: flags.ignore_case, multiline: true })?.map(Matcher::File));
        }
        if flags.fuzzy && !flags.regex {
            return Ok(Some(Matcher::Terms(words(&text.to_lowercase()).map(str::to_string).collect())));
        }
        let options = Options { ignore_case: flags.ignore_case, multiline: false };
        let Some(pattern) = compiled(&bounded, options)? else { return Ok(None) };
        Ok(Some(Matcher::Line { pattern, start: compiled(&source, options)? }))
    }

    pub fn is_multiline(&self) -> bool {
        matches!(self, Matcher::File(_))
    }

    fn is_match(&self, line: &str) -> Result<bool, Exhausted> {
        match self {
            Matcher::Terms(terms) => {
                let line = line.to_lowercase();
                Ok(terms.iter().all(|term| line.contains(term.as_str())))
            }
            Matcher::Line { pattern, .. } | Matcher::File(pattern) => pattern.is_match(line),
        }
    }

    /// The hits in a file, `None` when it holds none.
    pub fn hits_in(&self, path: &str, text: &str) -> Result<Option<FileHits>, Exhausted> {
        let mut found = FileHits { path: path.to_string(), plain_use: true, ..FileHits::default() };
        if let Matcher::File(pattern) = self {
            found.spans = spans(text, pattern)?;
            found.hits = found.spans.iter().map(|span| span.start).collect();
        } else {
            for (at, line) in split_lines(text).into_iter().enumerate() {
                if !self.is_match(line)? {
                    continue;
                }
                found.hits.push(at);
                found.whole += usize::from(match self {
                    Matcher::Line { start: Some(start), .. } => has_whole_hit(line, start)?,
                    _ => true,
                });
            }
        }
        if found.hits.is_empty() {
            return Ok(None);
        }
        found.text = text.to_string();
        Ok(Some(found))
    }
}

/// The pattern whose matches `-o` prints.
pub fn extractor(text: &str, flags: &Flags) -> Result<Option<Pattern>, Stop> {
    if flags.fuzzy && !flags.regex {
        let terms: Vec<String> = words(text).map(escaped).collect();
        return compiled(&terms.join("|"), Options { ignore_case: true, multiline: false });
    }
    let source = source_of(text, flags);
    let source = if flags.word { whole_words(&source) } else { source };
    compiled(&source, Options { ignore_case: flags.ignore_case, multiline: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_inside_a_longer_name_counts_less() {
        let matcher = Matcher::new("ring::", &Flags::new()).unwrap().unwrap();
        let found = matcher.hits_in("a.rs", "String::new\ncrate::ring::x\nnothing\n").unwrap().unwrap();
        assert_eq!((found.hits, found.whole), (vec![0, 1], 1));
    }

    #[test]
    fn whole_words_and_scattered_terms() {
        let flags = Flags { word: true, ..Flags::new() };
        let words = Matcher::new("cat", &flags).unwrap().unwrap();
        assert!(words.is_match("a cat.").unwrap() && !words.is_match("concat").unwrap());
        let fuzzy = Matcher::new("Two one", &Flags { fuzzy: true, ..Flags::new() }).unwrap().unwrap();
        assert!(fuzzy.is_match("ONE, two").unwrap() && !fuzzy.is_match("one").unwrap());
    }
}
