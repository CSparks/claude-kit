//! A bash line whose double-quoted texts hold substitutions with quotes of their own, written for judging: no quote
//! stands inside another, and the commands of every substitution follow the command that holds it. `echo "a $(b "c")"`
//! becomes `echo "a "$(b "c")"" ; (b "c"` and a line with `)`, so each is a segment in the loop and folder it runs in.
//!
//! Every step gives what it read or the [`Stop`] that names why it cannot, so no line ends unread without a reason.
//! [`unnested`] stops at comments, heredocs, `case`, `$'` and quotes in `${}`; [`unnested_lines`] reads them.

mod ansi;
mod heredoc;
mod parameter;
mod position;
mod rewritten;
mod stop;
#[cfg(test)]
mod tests;
mod words;

pub use stop::{Hides, Stop};

use heredoc::Heredoc;
use position::{joined, lead, Place};

/// Each level repeats what it holds.
const MOST_LEVELS: usize = 5;

/// The lines of a text read for certain.
#[derive(Debug, PartialEq, Eq)]
pub struct Lines {
    /// What to judge in their place.
    pub text: String,
    /// Why the lines below them are not read, where there are any.
    pub stopped: Result<(), Stop>,
}

struct Reader<'a> {
    rest: &'a str,
    /// The character before `rest`; `None` at the start.
    before: Option<char>,
    out: String,
    level: usize,
    /// How many of the levels are `case` statements.
    cases: usize,
    /// A comment is left out, where it is plain that it ends no quote or substitution, and what [`rewritten`],
    /// [`heredoc`] and [`parameter`] name is written anew.
    rewrites: bool,
    place: Place,
    /// The heredocs whose texts follow the line.
    heredocs: Vec<Heredoc>,
    /// How much is written up to the last newline that stands in no command.
    kept: usize,
}

/// Where a run of commands ends.
#[derive(Clone, Copy, PartialEq)]
enum Ends {
    Text,
    Bracket,
    /// At the end of one arm of a `case` statement.
    Arm,
}

/// What follows the word that starts where a command may.
enum Step {
    Read,
    Passed,
    Done,
}

fn starts_word(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '('))
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, level: usize, rewrites: bool) -> Self {
        let (place, heredocs) = (Place::default(), Vec::new());
        Reader { rest: text, before: None, out: String::new(), level, cases: 0, rewrites, place, heredocs, kept: 0 }
    }

    /// Copies `bytes` of the text; the caller names a length that ends at a character.
    fn copy(&mut self, bytes: usize) {
        self.out.push_str(&self.rest[..bytes]);
        self.pass(bytes);
    }

    /// Reads past `bytes` of the text that are not written.
    fn pass(&mut self, bytes: usize) {
        let (passed, rest) = self.rest.split_at(bytes);
        self.before = passed.chars().next_back().or(self.before);
        self.rest = rest;
    }

    fn copy_char(&mut self) -> Result<(), Stop> {
        self.copy(self.rest.chars().next().ok_or(Stop::Torn)?.len_utf8());
        Ok(())
    }

    /// Passes the comment that starts here: its text runs nothing, and its line goes on into none. Inside brackets or
    /// backticks one that holds a quote or a bracket may end them.
    fn skip_comment(&mut self) -> Result<(), Stop> {
        let (comment, rest) = self.rest.split_at(self.rest.find('\n').unwrap_or(self.rest.len()));
        let plain = self.level == self.cases || !comment.contains(['"', '\'', '`', '(', ')']);
        if !(self.rewrites && plain) {
            return Err(Stop::Comment);
        }
        self.rest = rest;
        Ok(())
    }

    /// Whether an operator stands here, not a part of a redirection.
    fn ends_command(&self, next: char) -> bool {
        let redirects = matches!(self.before, Some('>' | '<'));
        match next {
            ';' | '\n' | ')' => true,
            '|' => !redirects,
            '&' => !redirects && !self.rest.starts_with("&>"),
            _ => false,
        }
    }

    /// Writes the commands of the substitutions the command before held, the closer on a line of its own so that it is
    /// no word of the last one.
    fn write_held(&mut self, held: &mut Vec<String>) {
        for commands in held.drain(..) {
            self.out.push_str(&format!(" ; ({commands}\n)"));
        }
    }

    /// Takes the word that starts here for what it is where it stands.
    fn start_word(&mut self, ends: Ends) -> Result<Step, Stop> {
        let word = joined(self.rest);
        let whole = lead(self.rest) == word;
        let leads = self.place == Place::Command;
        match word.as_str() {
            "case" if !self.rewrites && self.rest["case".len()..].chars().next().is_none_or(char::is_whitespace) => Err(Stop::Form),
            "case" if self.rewrites && leads && whole => self.case().map(|()| Step::Passed),
            "esac" if leads && whole && ends == Ends::Arm => Ok(Step::Done),
            "case" | "esac" | "coproc" if self.rewrites && leads => Err(Stop::Form),
            _ => {
                self.enter_word(&word);
                Ok(Step::Read)
            }
        }
    }

    /// Reads commands: to the end of the text, past the `)` that closes them, or past the end of an arm but not past an
    /// `esac`.
    fn commands(&mut self, ends: Ends) -> Result<(), Stop> {
        let owed = self.heredocs.len();
        let mut held = Vec::new();
        loop {
            let Some(next) = self.rest.chars().next() else {
                self.write_held(&mut held);
                return if ends == Ends::Text { Ok(()) } else { Err(Stop::Torn) };
            };
            if next == '\n' && !self.heredocs.is_empty() {
                if owed > 0 {
                    return Err(Stop::Heredoc);
                }
                held.extend(self.pass_heredocs()?);
                continue;
            }
            if self.rewrites && self.rest.starts_with("\\\n") {
                // The line goes on: nothing stands between what is before it and what follows.
                let before = self.before;
                self.copy(2);
                self.before = before;
                continue;
            }
            if starts_word(self.before) && next == '#' {
                self.skip_comment()?;
                continue;
            }
            if self.is_word_start(next) {
                match self.start_word(ends)? {
                    Step::Read => {}
                    Step::Passed => continue,
                    Step::Done => return Ok(()),
                }
            }
            if self.ends_command(next) {
                self.write_held(&mut held);
                self.pass_operator();
            }
            if next == '\n' && self.level == 0 {
                self.kept = self.out.len();
            }
            if ends == Ends::Arm && self.pass_arm_end() {
                return Ok(());
            }
            if next == ')' {
                if ends != Ends::Bracket {
                    return Err(Stop::Form);
                }
                if self.heredocs.len() > owed {
                    return Err(Stop::Heredoc);
                }
                self.copy(1);
                return Ok(());
            }
            self.piece(next, &mut held)?;
        }
    }
}

/// The line to judge in place of `line`, `None` when it cannot be read for certain.
pub fn unnested(line: &str) -> Option<String> {
    let mut reader = Reader::new(line, 0, false);
    reader.commands(Ends::Text).ok().map(|()| reader.out)
}

/// The lines of `text` read for certain, its comments left out: all, or those above the first line that cannot be read.
pub fn unnested_lines(text: &str) -> Lines {
    let mut reader = Reader::new(text, 0, true);
    let stopped = reader.commands(Ends::Text);
    if stopped.is_err() {
        reader.out.truncate(reader.kept);
    }
    Lines { text: reader.out, stopped }
}
