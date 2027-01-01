//! The pieces of a word: quoted texts, substitutions, groups and single characters.

use super::{Ends, Reader, Stop, MOST_LEVELS};

/// The text between the backtick `text` starts with and the one that closes it, its escapes undone as bash does before it
/// runs it (`\"` too inside double quotes), and the length read.
fn backtick_body(text: &str, quoted: bool) -> Result<(String, usize), Stop> {
    let mut body = String::new();
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '`' => return Ok((body, at + 1)),
            '\\' => {
                let (_, escaped) = chars.next().ok_or(Stop::Torn)?;
                if !(matches!(escaped, '`' | '\\' | '$') || quoted && escaped == '"') {
                    body.push('\\');
                }
                body.push(escaped);
            }
            _ => body.push(c),
        }
    }
    Err(Stop::Torn)
}

impl Reader<'_> {
    /// Copies a backslash with what it escapes.
    pub(super) fn copy_escaped(&mut self) -> Result<(), Stop> {
        if self.rewrites && self.rest.len() == 1 {
            // At the end of the text it escapes nothing, and the line runs.
            self.pass(1);
            return Ok(());
        }
        self.copy(1);
        self.copy_char()?;
        // An escaped character starts no word and opens nothing with what follows.
        self.before = Some('\\');
        Ok(())
    }

    /// Copies the `$(...)` that opens here and gives its commands.
    pub(super) fn copy_substitution(&mut self) -> Result<String, Stop> {
        self.copy(2);
        let from = self.out.len();
        let around = std::mem::take(&mut self.place);
        self.nested()?;
        self.place = around;
        Ok(self.out[from..self.out.len() - 1].to_string())
    }

    pub(super) fn nested(&mut self) -> Result<(), Stop> {
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        self.level += 1;
        self.commands(Ends::Bracket)?;
        self.level -= 1;
        Ok(())
    }

    /// Writes the backtick substitution that opens here as `$(...)` and gives its commands.
    pub(super) fn copy_backticks(&mut self, quoted: bool) -> Result<String, Stop> {
        let (body, end) = backtick_body(self.rest, quoted)?;
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        let mut inner = Reader::new(&body, self.level + 1, self.rewrites);
        // Bash reads the body when it runs it, so the rest of the line runs whatever the body leaves open.
        inner.commands(Ends::Text).map_err(|stop| if stop == Stop::Torn { Stop::Backticks } else { stop })?;
        self.out.push_str(&format!("$({})", inner.out));
        self.before = Some(')');
        self.rest = &self.rest[end..];
        Ok(inner.out)
    }

    /// Copies the substitution that opens here with the double quote around it closed.
    pub(super) fn substitution_in_quotes(&mut self, held: &mut Vec<String>) -> Result<(), Stop> {
        self.out.push('"');
        held.push(if self.rest.starts_with('`') { self.copy_backticks(true)? } else { self.copy_substitution()? });
        self.out.push('"');
        Ok(())
    }

    /// Reads what starts with `next`: one character, or a quoted text, group or substitution whole.
    pub(super) fn piece(&mut self, next: char, held: &mut Vec<String>) -> Result<(), Stop> {
        match next {
            '\\' => self.copy_escaped()?,
            '`' => held.push(self.copy_backticks(false)?),
            '\'' | '"' if self.before == Some('$') && !self.rewrites => return Err(Stop::Spelling),
            '\'' if self.before == Some('$') => self.copy_ansi()?,
            '"' if self.before == Some('$') => {
                // A text to be translated: it is read as one without the `$`.
                self.out.pop();
                self.double_quoted(held)?;
            }
            '\'' => {
                let end = self.rest[1..].find('\'').ok_or(Stop::Torn)?;
                self.copy(end + 2);
            }
            '"' => self.double_quoted(held)?,
            '$' if self.rest.starts_with("$$") => {
                self.copy(2);
                self.before = Some('\\');
            }
            '$' if self.rest.starts_with("${") => self.parameter(false, held)?,
            '$' | '(' if self.copy_arithmetic() => {}
            '$' | '<' | '>' if self.rest[1..].starts_with('(') => held.push(self.copy_substitution()?),
            '<' if self.rest.starts_with("<<<") => self.copy(3),
            '<' if self.rest.starts_with("<<") && !self.rewrites => return Err(Stop::Heredoc),
            '<' if self.rest.starts_with("<<") => self.open_heredoc()?,
            '(' => self.copy_group()?,
            _ => self.copy_char()?,
        }
        Ok(())
    }

    /// Reads a double-quoted text, closing the quote around each substitution in it.
    fn double_quoted(&mut self, held: &mut Vec<String>) -> Result<(), Stop> {
        self.copy(1);
        loop {
            match self.rest.chars().next().ok_or(Stop::Torn)? {
                '"' => {
                    self.copy(1);
                    return Ok(());
                }
                '\\' if self.rewrites && self.rest.starts_with("\\`") => {
                    // An escaped backtick is text, which single quotes say without doubt.
                    self.pass(2);
                    self.out.push_str(r#""'`'""#);
                    self.before = Some('\\');
                }
                '\\' => self.copy_escaped()?,
                '`' => self.substitution_in_quotes(held)?,
                '$' if self.rest.starts_with("$$") => self.copy(2),
                '$' if self.rest.starts_with("${") => self.parameter(true, held)?,
                '$' if self.copy_arithmetic() => {}
                '$' if self.rest.starts_with("$(") => self.substitution_in_quotes(held)?,
                _ => self.copy_char()?,
            }
        }
    }
}
