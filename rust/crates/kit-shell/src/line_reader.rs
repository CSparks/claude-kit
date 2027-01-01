//! A bash line written for judging: no quote stands inside another, and the commands of a substitution stand before the
//! command that holds them, as bash runs them: `echo "a $(b "c")"` becomes ` (b "c"` and `) && echo "a "$(b "c")""`.
//! Only a list of forms is read, by bash's own rules; any other ends the reading with the [`Stop`] that names why.
//!
//! [`unnested`] stops at comments, heredocs, `case`, `$'` and quotes in `${}` too, and writes the commands of a
//! substitution behind the command; [`unnested_lines`] reads them.

mod ansi;
mod braces;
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
    /// The same without the texts of its parameters and the variables where a command is due, where it has any: what bash
    /// runs when they hold nothing.
    pub without_texts: Option<String>,
    /// Why the lines below them are not read, where there are any.
    pub stopped: Result<(), Stop>,
}

/// How many parameters with a text of their own were read.
#[derive(Clone, Copy, Default)]
struct OwnTexts {
    quoted: usize,
    /// Nothing may stand in the place of one, so the word behind it may be the command.
    bare: usize,
}

impl OwnTexts {
    fn add(&mut self, quoted: bool) {
        *if quoted { &mut self.quoted } else { &mut self.bare } += 1;
    }
}

impl std::ops::AddAssign for OwnTexts {
    fn add_assign(&mut self, more: OwnTexts) {
        *self = OwnTexts { quoted: self.quoted + more.quoted, bare: self.bare + more.bare };
    }
}

/// How far the command that is read has come.
#[derive(Clone, Copy, PartialEq)]
enum Due {
    /// Nothing but variables, assignments and redirections stands in it.
    Command,
    /// Its first word is read.
    Word,
    Past,
}

struct Reader<'a> {
    rest: &'a str,
    /// The character before `rest` as far as it decides what follows; `None` at the start, `\` behind what ends no word.
    before: Option<char>,
    out: String,
    level: usize,
    /// How many of the levels are `case` statements.
    cases: usize,
    /// A comment is left out, where it is plain that it ends no quote or substitution, and what [`rewritten`],
    /// [`heredoc`] and [`parameter`] name is written anew.
    rewrites: bool,
    /// The text of a parameter stands in its place.
    gives: bool,
    own_texts: OwnTexts,
    place: Place,
    due: Due,
    /// Where the word that [`Due::Word`] names starts in `out`.
    word: usize,
    /// Where the command that is read starts in `out`.
    command: usize,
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

/// The only blanks bash splits words at, the newline aside.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

fn starts_word(before: Option<char>) -> bool {
    before.is_none_or(|c| is_blank(c) || matches!(c, '\n' | ';' | '&' | '|' | '(' | ')'))
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, rewrites: bool, gives: bool) -> Self {
        Reader {
            rest: text,
            before: None,
            out: String::new(),
            level: 0,
            cases: 0,
            rewrites,
            gives,
            own_texts: OwnTexts::default(),
            place: Place::default(),
            due: Due::Command,
            word: 0,
            command: 0,
            heredocs: Vec::new(),
            kept: 0,
        }
    }

    /// A reader of a text inside this one.
    fn inside<'b>(&self, text: &'b str, level: usize) -> Reader<'b> {
        Reader { level, ..Reader::new(text, self.rewrites, self.gives) }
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

    /// Passes a backslash at the end of a line: nothing stands between what is before it and what follows.
    fn join_lines(&mut self) -> Result<(), Stop> {
        let rest = &self.rest[2..];
        // Two halves of one operator are not put together here.
        if matches!(self.before, Some('$' | '<' | '>' | ';' | '(')) && rest.starts_with(['(', '<', '>', ';', '&', '|', '-', '{', '\'', '"', '[', '\\']) {
            return Err(Stop::Form);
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

    /// Writes the commands of the substitutions the command held, each closer on a line of its own so that it is no word
    /// of the last one. They join the `&&` chain of the command: where it runs, so did they.
    fn write_held(&mut self, held: &mut Vec<String>) {
        if self.rewrites {
            let before: String = held.drain(..).map(|commands| format!(" ({commands}\n) && ")).collect();
            self.out.insert_str(self.command, &before);
            return;
        }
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
            _ if self.rewrites && leads && Self::is_pattern(&word) => Err(Stop::Words),
            _ => {
                self.enter_word(&word);
                Ok(if self.write_lists() { Step::Passed } else { Step::Read })
            }
        }
    }

    /// Reads commands: to the end of the text, past the `)` that closes them, or past the end of an arm but not past an
    /// `esac`.
    fn commands(&mut self, ends: Ends) -> Result<(), Stop> {
        let around = (self.command, self.due);
        (self.command, self.due) = (self.out.len(), Due::Command);
        self.run_of_commands(ends)?;
        (self.command, self.due) = around;
        Ok(())
    }

    fn run_of_commands(&mut self, ends: Ends) -> Result<(), Stop> {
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
                self.join_lines()?;
                continue;
            }
            if next == '#' && (starts_word(self.before) || matches!(self.before, Some('<' | '>'))) {
                self.skip_comment()?;
                continue;
            }
            if self.is_word_start(next) {
                match self.start_word(ends)? {
                    Step::Read => {}
                    Step::Passed => continue,
                    Step::Done => {
                        self.write_held(&mut held);
                        return Ok(());
                    }
                }
            }
            let operator = self.ends_command(next);
            if operator {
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
            if operator {
                (self.command, self.due) = (self.out.len(), Due::Command);
            }
        }
    }
}

/// The line to judge in place of `line`, `None` when it cannot be read for certain.
pub fn unnested(line: &str) -> Option<String> {
    let mut reader = Reader::new(line, false, true);
    reader.commands(Ends::Text).ok().map(|()| reader.out)
}

/// Where a carriage return stands that joins what is on either side of it: the bash of Git for Windows drops each one,
/// in quotes too. At the end of a line it joins nothing but a backslash before it.
fn dropped_return(text: &str) -> Option<usize> {
    let ends_line = |at: usize| text[at + 1..].is_empty() || text[at + 1..].starts_with('\n');
    text.match_indices('\r').map(|(at, _)| at).find(|at| !ends_line(*at) || text[..*at].ends_with('\\'))
}

/// The lines of `text` read for certain, its comments left out: all, or those above the first line that cannot be read.
pub fn unnested_lines(text: &str) -> Lines {
    let doubtful = dropped_return(text);
    let text = doubtful.map_or(text, |at| &text[..text[..at].rfind('\n').unwrap_or(0)]);
    let read = |gives: bool| {
        let mut reader = Reader::new(text, true, gives);
        let stopped = reader.commands(Ends::Text);
        if stopped.is_err() {
            reader.out.truncate(reader.kept);
        }
        (reader.out, reader.own_texts, stopped)
    };
    let (given, own_texts, mut stopped) = read(true);
    let without = (own_texts.quoted + own_texts.bare > 0).then(|| read(false));
    stopped = stopped.and(without.as_ref().map_or(Ok(()), |(_, _, stopped)| *stopped));
    let without_texts = without.map(|(text, _, _)| text);
    if own_texts.bare > 1 && stopped.is_ok() {
        // Each may stand there or not, and only all and none of them are judged.
        stopped = Err(Stop::Expansion);
    }
    if doubtful.is_some() {
        stopped = Err(Stop::Character);
    }
    Lines { text: given, without_texts, stopped }
}
