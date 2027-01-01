//! What is written anew for judging: a `$'...'` string as a plain one, and a `case` statement as `{ : word ; arm ; arm ; }`.
//! Its patterns are left out, and its braces tell a reader of folders that no arm is sure to run.

use super::ansi::ansi_text;
use super::position::{lead, Place};
use super::{is_blank, Ends, Reader, Stop, MOST_LEVELS};

impl Reader<'_> {
    /// Writes the `$'...'` whose `$` is written already as the same word in plain quotes.
    pub(super) fn copy_ansi(&mut self) -> Result<(), Stop> {
        let (text, length) = ansi_text(self.rest)?;
        self.out.pop();
        self.out.push_str(&format!("'{}'", text.replace('\'', r#"'"'"'"#)));
        self.pass(length);
        Ok(())
    }

    /// Writes the commands `held` as commands of their own.
    fn write_apart(&mut self, held: Vec<String>) {
        for commands in held {
            self.out.push_str(&format!(" ({commands}\n) ;"));
        }
    }

    /// Passes blanks and newlines, and the texts of the heredocs of the line before.
    fn pass_blanks(&mut self) -> Result<(), Stop> {
        while let Some(next) = self.rest.chars().next().filter(|c| is_blank(*c) || *c == '\n') {
            if next != '\n' || self.heredocs.is_empty() {
                self.pass(next.len_utf8());
                continue;
            }
            let held = self.pass_heredocs()?;
            self.write_apart(held);
        }
        Ok(())
    }

    /// Passes the `;;`, `;&` or `;;&` that stands here.
    pub(super) fn pass_arm_end(&mut self) -> bool {
        let end = [";;&", ";;", ";&"].into_iter().find(|end| self.rest.starts_with(end));
        if let Some(end) = end {
            self.pass(end.len());
        }
        end.is_some()
    }

    /// The length of the piece of a pattern that starts with `next`. One that may run a command or hold a bracket is not
    /// read.
    fn pattern_piece(&self, next: char) -> Result<usize, Stop> {
        let quoted = |quote: char| self.rest[1..].find(quote).map(|end| &self.rest[..end + 2]).ok_or(Stop::Torn);
        match next {
            '\\' => match self.rest[1..].chars().next() {
                Some('\n') => Err(Stop::Form),
                escaped => Ok(1 + escaped.ok_or(Stop::Torn)?.len_utf8()),
            },
            '\'' if self.before != Some('$') => quoted(next).map(str::len),
            '"' if self.before != Some('$') => {
                let text = quoted(next)?;
                if text.contains(['\\', '`', '$']) { Err(Stop::Form) } else { Ok(text.len()) }
            }
            '{' if self.before == Some('$') => Err(Stop::Form),
            '\'' | '"' | '`' | '(' | '\n' | ';' | '&' | '<' | '>' | '#' => Err(Stop::Form),
            other if other.is_control() && other != '\t' || other.is_whitespace() && !is_blank(other) => Err(Stop::Character),
            other => Ok(other.len_utf8()),
        }
    }

    /// Passes a pattern and the bracket behind it.
    fn pass_pattern(&mut self) -> Result<(), Stop> {
        self.pass(usize::from(self.rest.starts_with('(')));
        loop {
            let next = self.rest.chars().next().ok_or(Stop::Torn)?;
            if next == ')' {
                self.pass(1);
                return Ok(());
            }
            self.pass(self.pattern_piece(next)?);
        }
    }

    /// Writes the `case` statement that starts here.
    pub(super) fn case(&mut self) -> Result<(), Stop> {
        if self.level == MOST_LEVELS {
            return Err(Stop::Deep);
        }
        (self.level, self.cases) = (self.level + 1, self.cases + 1);
        self.arms()?;
        (self.level, self.cases) = (self.level - 1, self.cases - 1);
        Ok(())
    }

    fn arms(&mut self) -> Result<(), Stop> {
        self.pass("case".len());
        self.pass_blanks()?;
        self.out.push_str("{ : ");
        self.place = Place::Word;
        let mut held = Vec::new();
        while let Some(next) = self.rest.chars().next().filter(|c| !is_blank(*c) && *c != '\n') {
            if self.rest.starts_with("\\\n") || self.ends_command(next) || next == '(' {
                return Err(Stop::Form);
            }
            self.piece(next, &mut held)?;
        }
        self.out.push_str(" ;");
        self.write_apart(held);
        self.pass_blanks()?;
        if lead(self.rest) != "in" {
            return Err(if self.rest.is_empty() { Stop::Torn } else { Stop::Form });
        }
        self.pass("in".len());
        loop {
            self.pass_blanks()?;
            while self.rest.starts_with('#') {
                self.skip_comment()?;
                self.pass_blanks()?;
            }
            if lead(self.rest) == "esac" {
                self.out.push_str(" }");
                self.pass("esac".len());
                self.place = Place::Command;
                return Ok(());
            }
            self.pass_pattern()?;
            (self.before, self.place) = (None, Place::Command);
            self.out.push(' ');
            self.commands(Ends::Arm)?;
            self.out.push_str(" ;");
        }
    }
}
