//! Brace lists in the arguments of a command: `a/{b,c}` is written as the words `a/b a/c` bash makes of it.

use super::position::{lead, Place};
use super::{Due, Reader};

/// A word may make this many words.
const MOST_WORDS: usize = 200;

/// The items of what stands between two braces. `None` where bash makes no list of it or it is not read.
fn items(held: &str) -> Option<Vec<String>> {
    if held.contains(',') {
        return Some(held.split(',').map(str::to_string).collect());
    }
    let (from, to) = held.split_once("..")?;
    let digits = |end: &str| !end.is_empty() && end.chars().all(|c| c.is_ascii_digit());
    if !digits(from) || !digits(to) {
        return None;
    }
    let (first, last): (usize, usize) = (from.parse().ok()?, to.parse().ok()?);
    if first.abs_diff(last) >= MOST_WORDS {
        return None;
    }
    let padded = [from, to].iter().any(|end| end.len() > 1 && end.starts_with('0'));
    let width = if padded { from.len().max(to.len()) } else { 0 };
    let mut numbers: Vec<String> = (first.min(last)..=first.max(last)).map(|number| format!("{number:0width$}")).collect();
    if first > last {
        numbers.reverse();
    }
    Some(numbers)
}

/// Whether each `$` in `text` starts a plain name.
fn names_variables(text: &str) -> bool {
    text.split('$').skip(1).all(|name| name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
}

/// Whether the braces around `held` are text whatever its one variable says: bash makes its lists first.
pub(super) fn holds_variable(held: &str) -> bool {
    held.strip_prefix('$').is_some_and(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) && names_variables(held)
}

/// What stands for the first quoted part of a word; the next characters stand for the others. None is plain text.
const QUOTED: u32 = 0xe000;
const MOST_QUOTED: u32 = 64;

/// The word `text` starts with, one character in the place of each quoted part, then those parts and its length. Quotes
/// hold no list, and bash copies them as they stand. `None` where one holds more than text and plain variables.
fn unquoted(text: &str) -> Option<(String, Vec<&str>, usize)> {
    let (mut word, mut quoted, mut at) = (String::new(), Vec::new(), 0);
    while let Some(next) = text[at..].chars().next() {
        let part = match next {
            '"' | '\'' => {
                let held = &text[at + 1..];
                let held = &held[..held.find(next)?];
                let reads_more = next == '"' && (held.contains(['\\', '`']) || !names_variables(held));
                if reads_more || held.contains(['\n', '\r']) {
                    return None;
                }
                word.push(char::from_u32(QUOTED + u32::try_from(quoted.len()).ok().filter(|count| *count < MOST_QUOTED)?)?);
                quoted.push(&text[at..at + held.len() + 2]);
                held.len() + 2
            }
            _ => {
                let part = lead(&text[at..]);
                let part = &part[..part.find(['"', '\'']).unwrap_or(part.len())];
                if part.is_empty() {
                    break;
                }
                word.push_str(part);
                part.len()
            }
        };
        at += part;
    }
    Some((word, quoted, at))
}

fn stands_for(c: char) -> Option<usize> {
    u32::from(c).checked_sub(QUOTED).filter(|at| *at < MOST_QUOTED).map(|at| at as usize)
}

/// The words bash makes of `word`, `None` where it is not plain or holds no list. A variable in it stands in each.
fn words(word: &str, quoted: &[&str]) -> Option<Vec<String>> {
    let plain = |c: char| c.is_alphanumeric() || "_-./*?:%+@={},$".contains(c) || stands_for(c).is_some_and(|at| at < quoted.len());
    if !word.contains('{') || !word.chars().all(plain) || !names_variables(word) {
        return None;
    }
    let mut made = vec![String::new()];
    let mut rest = word;
    while let Some((before, behind)) = rest.split_once('{') {
        let (held, after) = behind.split_once('}')?;
        let list = if held.is_empty() { vec!["{}".to_string()] } else { items(held).filter(|_| !held.contains('{'))? };
        if before.contains('}') || made.len() * list.len() > MOST_WORDS {
            return None;
        }
        made = made.iter().flat_map(|start| list.iter().map(move |item| format!("{start}{before}{item}"))).collect();
        rest = after;
    }
    (!rest.contains('}')).then(|| made.into_iter().map(|start| start + rest).collect())
}

impl Reader<'_> {
    /// Writes the word that starts here as the words its lists make, `false` when it is no such argument.
    pub(super) fn write_lists(&mut self) -> bool {
        if !self.rewrites || self.due != Due::Past || self.place == Place::Operand {
            return false;
        }
        let Some((word, quoted, length)) = unquoted(self.rest) else { return false };
        let Some(made) = words(&word, &quoted) else { return false };
        for c in made.join(" ").chars() {
            match stands_for(c).and_then(|at| quoted.get(at)) {
                Some(part) => self.out.push_str(part),
                None => self.out.push(c),
            }
        }
        self.pass(length);
        true
    }
}
