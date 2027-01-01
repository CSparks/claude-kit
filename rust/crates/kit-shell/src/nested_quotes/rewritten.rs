//! What is written anew for judging: a `$'...'` string as a plain one, and a `case` statement as `{ : word ; arm ; arm ; }`.
//! Its patterns are left out, and its braces tell a reader of folders that no arm is sure to run.

use super::{Ends, Reader};

const COMMAND_WORDS: [&str; 8] = ["then", "do", "else", "elif", "time", "!", "{", "coproc"];

/// The word at the start of `text`, when it is `word` whole.
fn leads(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|rest| rest.chars().next().is_none_or(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')')))
}

/// Whether what is written so far ends where a command of its own starts, leading words such as `then` aside.
fn ends_a_command(written: &str) -> bool {
    let trimmed = written.trim_end();
    trimmed.is_empty() || written[trimmed.len()..].contains('\n') || trimmed.ends_with([';', '&', '|', '('])
}

fn starts_command(written: &str) -> bool {
    let trimmed = written.trim_end();
    let follows = |word: &str| trimmed.strip_suffix(word).is_some_and(|head| head.chars().next_back().is_none_or(char::is_whitespace));
    ends_a_command(written) || trimmed.ends_with(')') || COMMAND_WORDS.into_iter().any(follows)
}

/// The text of the `$'...'` whose quote `text` starts with, and the length read. An escape that names a character by its
/// number stays as it is written.
fn ansi_text(text: &str) -> Option<(String, usize)> {
    let mut read = String::new();
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '\'' => return Some((read, at + 1)),
            '\\' => match chars.next()?.1 {
                'n' => read.push('\n'),
                't' => read.push('\t'),
                'r' => read.push('\r'),
                plain @ ('\\' | '\'' | '"' | '?') => read.push(plain),
                other => read.extend(['\\', other]),
            },
            _ => read.push(c),
        }
    }
    None
}

impl Reader<'_> {
    /// Writes the `$'...'` whose `$` is written already as the same word in plain quotes.
    pub(super) fn copy_ansi(&mut self) -> Option<()> {
        let (text, length) = ansi_text(self.rest)?;
        self.out.pop();
        self.out.push_str(&format!("'{}'", text.replace('\'', r#"'"'"'"#)));
        self.pass(length);
        Some(())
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

    /// Whether a `case` statement starts here, and not an argument of that name.
    pub(super) fn opens_case(&self) -> bool {
        leads(self.rest, "case") && starts_command(&self.out)
    }

    /// Whether the `esac` of the statement stands here. `None` behind a bracket, where it may be a word of a command.
    pub(super) fn closes_case(&self) -> Option<bool> {
        if !leads(self.rest, "esac") {
            return Some(false);
        }
        (!self.out.trim_end_matches([' ', '\t']).ends_with(')')).then(|| ends_a_command(&self.out))
    }

    /// Passes the `;;`, `;&` or `;;&` that stands here.
    pub(super) fn pass_arm_end(&mut self) -> bool {
        let end = [";;&", ";;", ";&"].into_iter().find(|end| self.rest.starts_with(end));
        if let Some(end) = end {
            self.pass(end.len());
        }
        end.is_some()
    }

    /// Passes a pattern and the bracket behind it. One that runs a command, or holds a bracket of its own, gives `None`.
    fn pass_pattern(&mut self) -> Option<()> {
        self.pass(usize::from(self.rest.starts_with('(')));
        loop {
            let length = match self.rest.chars().next()? {
                ')' => {
                    self.pass(1);
                    return Some(());
                }
                '\\' => 1 + self.rest[1..].chars().next()?.len_utf8(),
                '\'' if self.before != Some('$') => self.rest[1..].find('\'')? + 2,
                '"' if self.before != Some('$') => {
                    let end = self.rest[1..].find('"')? + 2;
                    (!self.rest[..end].contains(['\\', '`', '$'])).then_some(end)?
                }
                '\'' | '"' | '`' | '(' | '\n' | ';' | '&' | '<' | '>' | '#' => return None,
                other => other.len_utf8(),
            };
            self.pass(length);
        }
    }

    /// Writes the `case` statement that starts here.
    pub(super) fn case(&mut self) -> Option<()> {
        (self.level, self.cases) = (self.level + 1, self.cases + 1);
        let read = (self.level <= super::MOST_LEVELS).then(|| self.arms()).flatten();
        (self.level, self.cases) = (self.level - 1, self.cases - 1);
        read
    }

    fn arms(&mut self) -> Option<()> {
        self.pass("case".len());
        self.pass_blanks();
        self.out.push_str("{ : ");
        let mut held = Vec::new();
        while let Some(next) = self.rest.chars().next().filter(|c| !c.is_whitespace()) {
            if self.ends_command(next) || next == '(' {
                return None;
            }
            self.piece(next, &mut held)?;
        }
        self.write_held(&mut held);
        self.pass_blanks();
        leads(self.rest, "in").then(|| self.pass("in".len()))?;
        loop {
            self.out.push_str(" ;");
            self.pass_blanks();
            while self.rest.starts_with('#') {
                self.skip_comment()?;
                self.pass_blanks();
            }
            if leads(self.rest, "esac") {
                self.out.push_str(" }");
                self.pass("esac".len());
                return Some(());
            }
            self.pass_pattern()?;
            self.before = None;
            self.commands(Ends::Arm)?;
        }
    }
}
