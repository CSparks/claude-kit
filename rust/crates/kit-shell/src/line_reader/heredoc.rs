//! Heredocs: their text is left out of what is judged, and the commands bash runs for an unquoted one are kept.

use super::{Reader, Stop};

pub(super) struct Heredoc {
    /// The line that ends it.
    mark: String,
    /// Tabs before the mark do not count.
    tabs: bool,
    /// Its text is taken as it is.
    literal: bool,
}

impl Reader<'_> {
    /// Passes the `<<` that stands here with its mark. The text follows the line.
    pub(super) fn open_heredoc(&mut self) -> Result<(), Stop> {
        let tabs = self.rest.starts_with("<<-");
        self.pass(if tabs { 3 } else { 2 });
        self.pass(self.rest.len() - self.rest.trim_start_matches([' ', '\t']).len());
        let (mut mark, mut literal) = (String::new(), false);
        while let Some(next) = self.rest.chars().next() {
            let length = match next {
                _ if next.is_whitespace() || matches!(next, ';' | '&' | '|' | '(' | ')' | '<' | '>') => break,
                '\\' => {
                    let escaped = self.rest[1..].chars().next().ok_or(Stop::Heredoc)?;
                    mark.push(escaped);
                    literal = true;
                    1 + escaped.len_utf8()
                }
                '\'' | '"' => {
                    let end = self.rest[1..].find(next).ok_or(Stop::Torn)?;
                    let quoted = &self.rest[1..end + 1];
                    if quoted.contains(['\\', '$', '`', '\n']) {
                        return Err(Stop::Heredoc);
                    }
                    mark.push_str(quoted);
                    literal = true;
                    end + 2
                }
                '$' | '`' => return Err(Stop::Heredoc),
                plain => {
                    mark.push(plain);
                    plain.len_utf8()
                }
            };
            self.pass(length);
        }
        if mark.is_empty() && !literal {
            return Err(Stop::Heredoc);
        }
        self.heredocs.push(Heredoc { mark, tabs, literal });
        Ok(())
    }

    /// Passes the newline that stands here and the texts of the open heredocs, up to the end of the last mark's line.
    /// Gives the commands bash runs for the texts.
    pub(super) fn pass_heredocs(&mut self) -> Result<Vec<String>, Stop> {
        let mut held = Vec::new();
        for heredoc in std::mem::take(&mut self.heredocs) {
            let text = self.rest.strip_prefix('\n').ok_or(Stop::Heredoc)?;
            let mut from = 0;
            let end = loop {
                let line = text.get(from..).and_then(|rest| rest.split('\n').next()).ok_or(Stop::Heredoc)?;
                let shown = if heredoc.tabs { line.trim_start_matches('\t') } else { line };
                if shown == heredoc.mark {
                    break from + line.len();
                }
                from += line.len() + 1;
            };
            if !heredoc.literal {
                held.extend(self.text_commands(&text[..from])?);
            }
            (self.rest, self.before) = (&text[end..], None);
        }
        Ok(held)
    }

    /// The commands bash runs for the text of an unquoted heredoc.
    fn text_commands(&self, text: &str) -> Result<Vec<String>, Stop> {
        let mut inner = Reader::new(text, self.level, true);
        let mut held = Vec::new();
        while let Some(next) = inner.rest.chars().next() {
            // What the text leaves open is torn for bash too, but the lines below it still run.
            inner.text_piece(next, &mut held).map_err(|stop| if stop == Stop::Torn { Stop::Heredoc } else { stop })?;
        }
        Ok(held)
    }

    fn text_piece(&mut self, next: char, held: &mut Vec<String>) -> Result<(), Stop> {
        match next {
            '\\' => self.copy_escaped()?,
            '`' => held.push(self.copy_backticks(false)?),
            '$' if self.rest.starts_with("${") => self.parameter(true, held)?,
            '$' if self.copy_arithmetic() => {}
            '$' if self.rest.starts_with("$(") => held.push(self.copy_substitution()?),
            _ => self.copy_char()?,
        }
        Ok(())
    }
}
