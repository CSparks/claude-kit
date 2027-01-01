//! `${...}` and `$((...))`. A parameter with a text of its own to give (`${x:-text}`) is written as that text, which may
//! be a command or an option; any other that holds quotes or substitutions is written as `${x}`.

use super::{Reader, Stop, MOST_LEVELS};

const QUOTES_AND_EXPANSIONS: [char; 6] = ['"', '\'', '`', '\\', '$', '{'];

/// Where the name of the `${` that `text` starts with ends, its subscript with it.
fn name_end(text: &str) -> Option<usize> {
    let named = |from: usize| text[from..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(|length| from + length);
    let start = "${".len();
    let marked = text[start..].starts_with(['#', '!']) && named(start + 1).is_some_and(|end| end > start + 1);
    let first = start + usize::from(marked);
    let end = match named(first)? {
        end if end > first => end,
        _ => start + text[start..].chars().next().filter(|c| "@*#?$!-".contains(*c))?.len_utf8(),
    };
    if !text[end..].starts_with('[') {
        return Some(end);
    }
    let close = end + text[end..].find(']')?;
    (!text[end..close].contains(QUOTES_AND_EXPANSIONS) && !text[end..close].contains('}')).then_some(close + 1)
}

/// Where the text starts that the `${` of `text` may give in place of its value; `None` for another operator or no text.
fn own_text(text: &str, name_end: usize) -> Option<usize> {
    let behind = &text[name_end..];
    let operator = [":-", ":=", ":+", "-", "=", "+"].into_iter().find(|operator| behind.starts_with(operator))?;
    (!behind[operator.len()..].starts_with('}')).then_some(name_end + operator.len())
}

/// The length of the `((...))` that `text` starts with, `None` when it may hold a command.
fn arithmetic(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' if text[..at].ends_with('$') => return None,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 1 {
                    return text[at + 1..].starts_with(')').then_some(at + 2);
                }
            }
            '\'' | '"' | '`' | ';' | '\n' | '\\' => return None,
            _ => {}
        }
    }
    None
}

impl Reader<'_> {
    /// Copies the `((...))` or `$((...))` that stands here when it is plain arithmetic.
    pub(super) fn copy_arithmetic(&mut self) -> bool {
        let sign = usize::from(self.rest.starts_with('$'));
        let length = Some(&self.rest[sign..]).filter(|text| self.rewrites && text.starts_with("((")).and_then(arithmetic);
        length.map(|length| self.copy(sign + length)).is_some()
    }

    /// Reads the `${...}` that stands here; `quoted` inside double quotes or a heredoc.
    pub(super) fn parameter(&mut self, quoted: bool, held: &mut Vec<String>) -> Result<(), Stop> {
        let text = self.rest;
        let plain = text.find('}').filter(|end| !text["${".len()..*end].contains(QUOTES_AND_EXPANSIONS));
        let name = name_end(text).filter(|_| self.rewrites);
        let own = name.and_then(|end| own_text(text, end));
        if let (Some(end), None) = (plain, own) {
            self.copy(end + 1);
            return Ok(());
        }
        let name = name.ok_or(if text.contains('}') { Stop::Expansion } else { Stop::Torn })?;
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        self.level += 1;
        let from = self.out.len();
        self.pass(own.unwrap_or(name));
        self.parameter_text(quoted, own.is_some(), held)?;
        if own.is_none() {
            self.out.truncate(from);
            self.out.push_str(&format!("{}}}", &text[..name]));
        }
        self.before = Some('}');
        self.level -= 1;
        Ok(())
    }

    /// Reads to past the `}` of a parameter. `gives` says that its text may stand in its place.
    fn parameter_text(&mut self, quoted: bool, gives: bool, held: &mut Vec<String>) -> Result<(), Stop> {
        // Inside double quotes of its own, where a `}` is text.
        let mut inner = false;
        loop {
            let next = self.rest.chars().next().ok_or(Stop::Torn)?;
            match next {
                '}' if !inner => {
                    self.pass(1);
                    return Ok(());
                }
                '\\' => self.copy_escaped()?,
                '$' if self.rest.starts_with("${") => self.parameter(quoted, held)?,
                '$' if self.copy_arithmetic() => {}
                '$' if self.rest.starts_with("$$") => self.copy(2),
                '`' if quoted => self.substitution_in_quotes(held)?,
                '$' if quoted && self.rest.starts_with("$(") => self.substitution_in_quotes(held)?,
                '$' if self.rest.starts_with("$(") => held.push(self.copy_substitution()?),
                '"' if quoted => {
                    self.pass(1);
                    inner = !inner;
                }
                '\'' if quoted && (gives || inner) => self.copy_char()?,
                '\'' if quoted => self.pass_quotes_in_quotes()?,
                '\'' | '"' if self.before == Some('$') => return Err(Stop::Expansion),
                '\'' | '"' | '`' => self.piece(next, held)?,
                ';' | '&' | '|' | '(' | ')' | '<' | '>' | '#' if !quoted => {
                    // No operator here, but one where it is written.
                    self.out.push('\\');
                    self.copy(1);
                }
                '\n' if !quoted => {
                    self.pass(1);
                    self.out.push(' ');
                }
                _ => self.copy_char()?,
            }
        }
    }

    /// Passes single quotes inside double ones where it does not matter whether they quote or are text.
    fn pass_quotes_in_quotes(&mut self) -> Result<(), Stop> {
        let end = self.rest[1..].find('\'').ok_or(Stop::Expansion)?;
        let held = &self.rest[1..end + 1];
        if held.contains(QUOTES_AND_EXPANSIONS) || held.contains('}') {
            return Err(Stop::Expansion);
        }
        self.pass(end + 2);
        Ok(())
    }
}
