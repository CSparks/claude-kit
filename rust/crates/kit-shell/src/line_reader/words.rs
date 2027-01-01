//! The pieces of a word: quoted texts, substitutions, groups and single characters.

use super::braces::holds_variable;
use super::position::{lead, Place};
use super::{is_blank, Due, Ends, Reader, Stop, MOST_LEVELS};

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
    /// Stops where the end of a line stands between a `$` and what it may open: bash puts the two together.
    fn joins_no_expansion(&self) -> Result<(), Stop> {
        if self.rewrites && self.before == Some('$') && self.rest.starts_with("\\\n") { Err(Stop::Form) } else { Ok(()) }
    }

    /// Copies a backslash with what it escapes.
    pub(super) fn copy_escaped(&mut self) -> Result<(), Stop> {
        if self.rewrites && self.rest.len() == 1 {
            // At the end of the text it escapes nothing, and the line runs.
            self.pass(1);
            return Ok(());
        }
        self.joins_no_expansion()?;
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
        // The word goes on behind the bracket.
        self.before = Some('\\');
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
        let mut inner = self.inside(&body, self.level + 1);
        // Bash reads the body when it runs it, so the rest of the line runs whatever the body leaves open.
        inner.commands(Ends::Text).map_err(|stop| if stop == Stop::Torn { Stop::Backticks } else { stop })?;
        self.own_texts += inner.own_texts;
        self.out.push_str(&format!("$({})", inner.out));
        self.before = Some('\\');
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

    /// Behind a reserved word, an assignment or a redirection a command is due still. One that stands at the command
    /// itself (`a>f`) counts too: the word it stands at leads the command all the same.
    fn due_behind_word(&self) -> Due {
        let word = self.out.get(self.word..).unwrap_or_default();
        if word.ends_with(['<', '>', '&', '|']) {
            return Due::Word;
        }
        if self.place == Place::Command || word.is_empty() || word.contains(['<', '>', '=']) { Due::Command } else { Due::Past }
    }

    /// Reads what starts with `next`: one character, or a quoted text, group or substitution whole.
    pub(super) fn piece(&mut self, next: char, held: &mut Vec<String>) -> Result<(), Stop> {
        match self.due {
            Due::Word if is_blank(next) => self.due = self.due_behind_word(),
            Due::Command if !is_blank(next) && next != '$' => (self.due, self.word) = (Due::Word, self.out.len()),
            _ => {}
        }
        match next {
            '$' if self.rewrites && self.variable() => {}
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
            '$' if self.rewrites && self.rest.starts_with("$[") => return Err(Stop::Form),
            '$' | '(' if self.copy_arithmetic(held)? => {}
            '$' | '<' | '>' if self.rest[1..].starts_with('(') => held.push(self.copy_substitution()?),
            '<' | '>' if self.rewrites && self.place == Place::Command => {
                // Behind a redirection a word is a command, and none is reserved.
                self.place = Place::Word;
                return self.piece(next, held);
            }
            '<' if self.rest.starts_with("<<<") => self.copy(3),
            '<' if self.rest.starts_with("<<") && !self.rewrites => return Err(Stop::Heredoc),
            '<' if self.rest.starts_with("<<") => self.open_heredoc()?,
            '(' => self.copy_group()?,
            '{' if self.rewrites && !self.is_plain_brace() => return Err(Stop::Words),
            '\n' | '\t' => self.copy_char()?,
            _ if self.rewrites && (next.is_whitespace() && next != ' ' || next.is_control()) => return Err(Stop::Character),
            _ => self.copy_char()?,
        }
        Ok(())
    }

    /// Whether the `{` that stands here opens a group or is text, and writes no words.
    fn is_plain_brace(&self) -> bool {
        let text = lead(&self.rest[1..]);
        let held = text.split_once('}').map_or(text, |(held, _)| held);
        if held.len() < text.len() && holds_variable(held) {
            return true;
        }
        text.is_empty() || !(held.contains(',') || held.contains("..") || held.contains(['{', '\'', '"', '\\', '$', '`']))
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
                '\\' if self.rewrites && self.rest.starts_with("\\\n") => {
                    self.joins_no_expansion()?;
                    self.pass(2);
                }
                '\\' => self.copy_escaped()?,
                '`' => self.substitution_in_quotes(held)?,
                '$' if self.rest.starts_with("$$") => self.copy(2),
                '$' if self.rest.starts_with("${") => self.parameter(true, held)?,
                '$' if self.rewrites && self.rest.starts_with("$[") => return Err(Stop::Form),
                '$' if self.copy_arithmetic(held)? => {}
                '$' if self.rest.starts_with("$(") => self.substitution_in_quotes(held)?,
                _ => self.copy_char()?,
            }
        }
    }
}
