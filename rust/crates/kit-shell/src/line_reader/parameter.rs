//! `${...}` and `$((...))`. A parameter with a text of its own to give (`${x:-text}`) is written as that text in one
//! reading and left out in the other; any other that holds quotes or substitutions is written as `${x}`.

use super::{is_blank, Due, Reader, Stop, MOST_LEVELS};

const QUOTES_AND_EXPANSIONS: [char; 6] = ['"', '\'', '`', '\\', '$', '{'];
/// What may follow the name of a parameter.
const OPERATORS: [char; 13] = ['}', ':', '-', '=', '+', '?', '#', '%', '/', '^', ',', '@', '~'];

/// Where the name of the `${` that `text` starts with ends, its subscript with it. `None` for what is no parameter.
fn name_end(text: &str) -> Option<usize> {
    let named = |from: usize| text[from..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(|length| from + length);
    let start = "${".len();
    let marked = text[start..].starts_with(['#', '!']) && named(start + 1).is_some_and(|end| end > start + 1);
    let first = start + usize::from(marked);
    let mut end = match named(first)? {
        end if end > first => end,
        _ => start + text[start..].chars().next().filter(|c| "@*#?$!-".contains(*c))?.len_utf8(),
    };
    if text[end..].starts_with('[') {
        let close = end + text[end..].find(']')?;
        if text[end..close].contains(QUOTES_AND_EXPANSIONS) || text[end..close].contains('}') {
            return None;
        }
        end = close + 1;
    }
    (text[end..].starts_with(OPERATORS) || marked && text[end..].starts_with("*}")).then_some(end)
}

/// Where the text starts that the `${` of `text` may give in place of its value; `None` for another operator or no text.
fn own_text(text: &str, name_end: usize) -> Option<usize> {
    let behind = &text[name_end..];
    let operator = [":-", ":=", ":+", "-", "=", "+"].into_iter().find(|operator| behind.starts_with(operator))?;
    (!behind[operator.len()..].starts_with('}')).then_some(name_end + operator.len())
}

/// The length of the `((...))` that `text` starts with, `None` when it is not plain.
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
            '\'' | '"' | '`' | ';' | '\n' | '\\' | '{' => return None,
            _ => {}
        }
    }
    None
}

impl Reader<'_> {
    /// Copies the `((...))` or `$((...))` that stands here, `false` when none does.
    pub(super) fn copy_arithmetic(&mut self, held: &mut Vec<String>) -> Result<bool, Stop> {
        let sign = usize::from(self.rest.starts_with('$'));
        if !self.rewrites || !self.rest[sign..].starts_with("((") {
            return Ok(false);
        }
        if let Some(length) = arithmetic(&self.rest[sign..]) {
            self.copy(sign + length);
            self.before = Some('\\');
            return Ok(true);
        }
        if sign == 0 {
            return Err(Stop::Form);
        }
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        self.level += 1;
        self.arithmetic_pieces(held)?;
        self.level -= 1;
        Ok(true)
    }

    /// Reads the `$((...))` that stands here piece by piece.
    fn arithmetic_pieces(&mut self, held: &mut Vec<String>) -> Result<(), Stop> {
        self.copy("$((".len());
        let mut depth = 2usize;
        loop {
            let next = self.rest.chars().next().ok_or(Stop::Torn)?;
            match next {
                '$' if self.rest.starts_with("${") => {
                    // Bash finds the brackets that close this first and runs what stands before a parameter left open.
                    let closes = self.rest.contains("))");
                    self.parameter(true, held).map_err(|stop| if stop == Stop::Torn && closes { Stop::Expansion } else { stop })?;
                }
                '$' if self.copy_arithmetic(held)? => {}
                '$' if self.rest.starts_with("$(") => held.push(self.copy_substitution()?),
                '(' => {
                    depth += 1;
                    self.copy(1);
                }
                ')' if depth == 2 => {
                    if !self.rest.starts_with("))") {
                        return Err(Stop::Form);
                    }
                    self.copy(2);
                    self.before = Some('\\');
                    return Ok(());
                }
                ')' => {
                    depth -= 1;
                    self.copy(1);
                }
                '\'' | '"' | '`' | ';' | '\n' | '\\' => return Err(Stop::Form),
                _ => self.copy_char()?,
            }
        }
    }

    /// Whether the variable that stands here is left out: where a command is due, one without a value hands the place to
    /// the word behind it.
    fn leaves_out(&mut self) -> bool {
        let due = self.rewrites && self.due != Due::Past;
        self.own_texts.quoted += usize::from(due);
        due && !self.gives
    }

    /// Reads the `$x`, `$1` or `$@` that stands here, `false` when none does.
    pub(super) fn variable(&mut self) -> bool {
        let name = &self.rest[1..];
        let length = match name.chars().next() {
            Some('@' | '*' | '0'..='9') => 1,
            Some(c) if c.is_ascii_alphabetic() || c == '_' => name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(name.len()),
            _ => return false,
        };
        if self.leaves_out() {
            self.pass(1 + length);
        } else {
            self.copy(1 + length);
        }
        true
    }

    /// Reads the `${...}` that stands here; `quoted` inside double quotes or a heredoc.
    pub(super) fn parameter(&mut self, quoted: bool, held: &mut Vec<String>) -> Result<(), Stop> {
        let text = self.rest;
        let name = name_end(text).ok_or(if text.contains('}') { Stop::Expansion } else { Stop::Torn })?;
        let own = own_text(text, name).filter(|_| self.rewrites);
        let plain = text.find('}').filter(|end| !text["${".len()..*end].contains(QUOTES_AND_EXPANSIONS));
        if let (Some(end), None) = (plain, own) {
            if quoted || !self.leaves_out() {
                self.copy(end + 1);
            } else {
                self.pass(end + 1);
            }
            return Ok(());
        }
        if !self.rewrites {
            return Err(Stop::Expansion);
        }
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        self.level += 1;
        let due = self.due;
        let left_out = !quoted && (self.leaves_out() || own.is_some() && !self.gives);
        let from = self.out.len();
        self.pass(own.unwrap_or(name));
        self.parameter_text(quoted, own.is_some(), held)?;
        if own.is_some() {
            self.own_texts.add(quoted);
        }
        if own.is_none() || !self.gives {
            self.out.truncate(from);
            if left_out {
                self.due = due;
            } else {
                self.out.push_str(&format!("{}}}", &text[..name]));
            }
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
                '$' if self.copy_arithmetic(held)? => {}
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
                _ if !quoted && !is_blank(next) => self.piece(next, held)?,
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
