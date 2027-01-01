//! Where in a line a command may start. A reserved word counts only there, and it is there only behind an operator, a
//! newline, a bracket, or another reserved word that itself counts.

use super::{is_blank, starts_word, Reader, Stop};
use crate::shell_lexer_rules::COMMAND_WORDS;

/// What ends a compound command; another reserved word may follow at once.
const CLOSERS: [&str; 4] = ["}", "fi", "done", "esac"];
/// What a name follows, and behind the name a reserved word.
const NAMED: [&str; 3] = ["for", "select", "function"];
/// The options of `time`, the only reserved word that takes any.
const TIME_OPTIONS: [&str; 2] = ["-p", "--"];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Place {
    #[default]
    Command,
    /// Behind a word of [`NAMED`].
    Name,
    /// Behind the first word of a command.
    Word,
    /// In `[[ ]]` or the brackets of an array, where no operator starts a command.
    Operand,
}

/// The unquoted word at the start of `text`.
pub(super) fn lead(text: &str) -> &str {
    &text[..text.find(|c: char| is_blank(c) || matches!(c, '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>')).unwrap_or(text.len())]
}

/// The [`lead`] as bash joins it over the ends of lines.
pub(super) fn joined(text: &str) -> String {
    let (mut word, mut rest) = (String::new(), text);
    loop {
        let part = lead(rest);
        let goes_on = part.strip_suffix('\\').filter(|_| rest[part.len()..].starts_with('\n'));
        let Some(head) = goes_on else { return word + part };
        word.push_str(head);
        rest = &rest[part.len() + 1..];
    }
}

impl Reader<'_> {
    /// Whether a word starts here with `next`.
    pub(super) fn is_word_start(&self, next: char) -> bool {
        starts_word(self.before) && !is_blank(next) && next != '\n' && next != '(' && !self.ends_command(next)
    }

    /// Whether the files of a folder decide what the first word of a command says.
    pub(super) fn is_pattern(word: &str) -> bool {
        word.contains(['*', '?', '[']) && !matches!(word, "[" | "[[") && !word.contains(['=', '$'])
    }

    /// Takes note of the word that starts here.
    pub(super) fn enter_word(&mut self, word: &str) {
        self.place = match self.place {
            Place::Command if word == "[[" => Place::Operand,
            Place::Command if NAMED.contains(&word) => Place::Name,
            Place::Command if [&COMMAND_WORDS[..], &CLOSERS, &TIME_OPTIONS].iter().any(|words| words.contains(&word)) => Place::Command,
            Place::Name => Place::Command,
            Place::Operand if word != "]]" => Place::Operand,
            _ => Place::Word,
        };
    }

    pub(super) fn pass_operator(&mut self) {
        if self.place != Place::Operand {
            self.place = Place::Command;
        }
    }

    /// Reads the `(...)` that opens here: a group of commands, the list of an array or the brackets behind a function's name.
    pub(super) fn copy_group(&mut self) -> Result<(), Stop> {
        let is_array = self.before == Some('=');
        let names_function = !is_array && self.rest[1..].trim_start_matches([' ', '\t']).starts_with(')');
        let around = self.place;
        let is_read = match around {
            Place::Command | Place::Name => starts_word(self.before),
            Place::Word => is_array || names_function && self.before != Some('$'),
            Place::Operand => self.before != Some('$'),
        };
        if self.rewrites && !is_read {
            return Err(Stop::Form);
        }
        self.copy(1);
        self.place = if is_array || around == Place::Operand { Place::Operand } else { Place::Command };
        self.nested()?;
        self.place = if around == Place::Word && names_function || around == Place::Name { Place::Command } else { around };
        if is_array {
            // The word goes on.
            self.before = Some('\\');
        } else if self.rewrites && self.place == Place::Command {
            // What follows is a word of its own, blank or not.
            self.before = Some(' ');
        }
        Ok(())
    }
}
