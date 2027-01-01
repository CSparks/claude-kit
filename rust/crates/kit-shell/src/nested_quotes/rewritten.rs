//! What is written anew for judging: a `$'...'` string as a plain one, and a `case` statement as `{ : word ; arm ; arm ; }`.
//! Its patterns are left out, and its braces tell a reader of folders that no arm is sure to run.

use super::ansi::{ansi_text, Ansi};
use super::position::{lead, Place};
use super::{Doubt, Ends, Reader};

impl Reader<'_> {
    /// Gives the line up for `doubt`.
    pub(super) fn unsure<T>(&mut self, doubt: Doubt) -> Option<T> {
        self.doubt = Some(doubt);
        None
    }

    /// Writes the `$'...'` whose `$` is written already as the same word in plain quotes.
    pub(super) fn copy_ansi(&mut self) -> Option<()> {
        match ansi_text(self.rest) {
            Ansi::Text(text, length) => {
                self.out.pop();
                self.out.push_str(&format!("'{}'", text.replace('\'', r#"'"'"'"#)));
                self.pass(length);
                self.rewritten = true;
                Some(())
            }
            Ansi::Unclosed => None,
            Ansi::Unsure => self.unsure(Doubt::Spelling),
        }
    }

    /// Reads past `bytes` of the text that are not written.
    fn pass(&mut self, bytes: usize) {
        let (passed, rest) = self.rest.split_at(bytes);
        self.before = passed.chars().next_back().or(self.before);
        self.rest = rest;
    }

    fn pass_blanks(&mut self) {
        self.pass(self.rest.len() - self.rest.trim_start().len());
    }

    /// Passes the `;;`, `;&` or `;;&` that stands here.
    pub(super) fn pass_arm_end(&mut self) -> bool {
        let end = [";;&", ";;", ";&"].into_iter().find(|end| self.rest.starts_with(end));
        if let Some(end) = end {
            self.pass(end.len());
        }
        end.is_some()
    }

    /// The length of the piece of a pattern that starts with `next`, `None` for one that may run a command or hold a
    /// bracket.
    fn pattern_piece(&self, next: char) -> Option<usize> {
        let quoted = |quote: char| self.rest[1..].find(quote).map(|end| &self.rest[..end + 2]);
        match next {
            '\\' => self.rest[1..].chars().next().map(|escaped| 1 + escaped.len_utf8()),
            '\'' if self.before != Some('$') => quoted(next).map(str::len),
            '"' if self.before != Some('$') => quoted(next).filter(|text| !text.contains(['\\', '`', '$'])).map(str::len),
            '\'' | '"' | '`' | '(' | '\n' | ';' | '&' | '<' | '>' | '#' => None,
            other => Some(other.len_utf8()),
        }
    }

    /// Passes a pattern and the bracket behind it.
    fn pass_pattern(&mut self) -> Option<()> {
        self.pass(usize::from(self.rest.starts_with('(')));
        loop {
            let next = self.rest.chars().next()?;
            if next == ')' {
                self.pass(1);
                return Some(());
            }
            let Some(length) = self.pattern_piece(next) else { return self.unsure(Doubt::Form) };
            self.pass(length);
        }
    }

    /// Writes the `case` statement that starts here.
    pub(super) fn case(&mut self) -> Option<()> {
        self.rewritten = true;
        if self.level == super::MOST_LEVELS {
            return self.unsure(Doubt::Form);
        }
        (self.level, self.cases) = (self.level + 1, self.cases + 1);
        let read = self.arms();
        (self.level, self.cases) = (self.level - 1, self.cases - 1);
        read
    }

    fn arms(&mut self) -> Option<()> {
        self.pass("case".len());
        self.pass_blanks();
        self.out.push_str("{ : ");
        self.place = Place::Word;
        let mut held = Vec::new();
        while let Some(next) = self.rest.chars().next().filter(|c| !c.is_whitespace()) {
            if self.ends_command(next) || next == '(' {
                return self.unsure(Doubt::Form);
            }
            self.piece(next, &mut held)?;
        }
        self.write_held(&mut held);
        self.pass_blanks();
        match lead(self.rest) {
            "in" => self.pass("in".len()),
            _ if self.rest.is_empty() => return None,
            _ => return self.unsure(Doubt::Form),
        }
        loop {
            self.out.push_str(" ;");
            self.pass_blanks();
            while self.rest.starts_with('#') {
                self.skip_comment()?;
                self.pass_blanks();
            }
            if lead(self.rest) == "esac" {
                self.out.push_str(" }");
                self.pass("esac".len());
                self.place = Place::Command;
                return Some(());
            }
            self.pass_pattern()?;
            (self.before, self.place) = (None, Place::Command);
            self.commands(Ends::Arm)?;
        }
    }
}
