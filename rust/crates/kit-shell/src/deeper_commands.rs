//! What a walker of commands inside commands says at its last level. It reads [`MAX_NESTING`] levels; what stands deeper is
//! handed back unread as [`Deeper`], and a gate that refuses such a command refuses one whose words stand there. The words
//! are read blind: each mark of the shell as a blank, and quotes and escapes once more as nothing (`g""it`).

use crate::command_lead::command_name;
use crate::folder_moves::is_move;
use crate::lead_command_walk::{command_runs, MAX_NESTING};
use crate::runner_texts::RunText;
use crate::shell_segments::segments;

pub const TOO_DEEP_MESSAGE: &str =
    "It stands inside more than 4 other commands, deeper than commands are read: write them one after the other.";

const QUOTES: [char; 5] = ['"', '\'', '`', '\\', '^'];
const MARKS: [char; 14] = ['$', '(', ')', '{', '}', '[', ']', '<', '>', ';', '|', '&', '=', ','];
/// What ends a line that goes on: in bash, PowerShell and cmd.
const CONTINUES: [char; 3] = ['\\', '`', '^'];
const FOLDER_OPTIONS: [&str; 5] = ["--git-dir", "--work-tree", "--chdir", "-execdir", "-okdir"];
const FOLDER_VARIABLES: [&str; 3] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"];

/// The command texts past the last level read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deeper {
    texts: Vec<String>,
}

/// What one segment runs, seen from its level.
pub struct Inner<'a> {
    /// The commands to read next, none at the last level.
    pub runs: Vec<RunText<'a>>,
    pub deeper: Deeper,
}

/// The commands the segment `text` runs, which stands inside `depth` others.
pub fn inner_runs<'a>(text: &str, shell: &'a str, depth: usize) -> Inner<'a> {
    let runs = command_runs(text, shell);
    if depth < MAX_NESTING {
        return Inner { runs, deeper: Deeper::default() };
    }
    Inner { runs: Vec::new(), deeper: Deeper { texts: runs.into_iter().map(|run| run.text).collect() } }
}

/// The name a word calls a program by, in lower case.
fn program(word: &str) -> String {
    command_name(word).to_ascii_lowercase()
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || MARKS.contains(&c)).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

/// Whether a line of `text` ends in `mark`.
fn continues(text: &str, mark: char) -> bool {
    text.contains(&format!("{mark}\n")) || text.contains(&format!("{mark}\r\n"))
}

/// `text` with each line that an odd run of `mark` ends joined to the next. Bash joins at a bare newline only.
fn joined(text: &str, mark: char) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').map(|body| if mark == '\\' { body } else { body.strip_suffix('\r').unwrap_or(body) });
        match body {
            Some(body) if body.chars().rev().take_while(|c| *c == mark).count() % 2 == 1 => out.push_str(&body[..body.len() - mark.len_utf8()]),
            _ => out.push_str(line),
        }
    }
    out
}

/// `text` with the lines `shell` continues joined, whatever the quoting: for a reading that cuts a doubted line at its
/// newlines.
pub fn joined_lines(text: &str, shell: &str) -> String {
    joined(text, if shell == "powershell" { '`' } else { '\\' })
}

/// The words of `text` in both blind readings, as it stands and with the continued lines of each shell joined.
fn readings(text: &str) -> Vec<Vec<String>> {
    let mut texts = vec![text.to_string()];
    texts.extend(CONTINUES.into_iter().filter(|mark| continues(text, *mark)).map(|mark| joined(text, mark)));
    texts.iter().flat_map(|text| [words(&text.replace(['"', '\'', '`', '^'], " ")), words(&text.replace(QUOTES, ""))]).collect()
}

/// `command` without its quotes, escapes and line continuations: a word split by any of them is whole in it. For a gate's
/// first look beside the text as typed.
pub fn unsplit(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    for line in command.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let goes_on = body.len() < line.len() && body.ends_with(CONTINUES);
        out.push_str(&if goes_on { body } else { line }.replace(QUOTES, ""));
    }
    out
}

/// Whether `command` names a folder change, or an option or variable that has git act in another folder. What stands
/// deeper than is read may then act in any.
pub fn may_act_elsewhere(command: &str) -> bool {
    let elsewhere = |word: &String| {
        let upper = word.to_ascii_uppercase();
        is_move(&command_name(word)) || word.starts_with("-C") || FOLDER_OPTIONS.contains(&word.as_str()) || FOLDER_VARIABLES.iter().any(|name| upper.ends_with(name))
    };
    readings(command).iter().flatten().any(elsewhere)
}

/// The words from each program `is` accepts up to the next one, the program by its [`program`] name.
fn commands_in(text: &str, is: &dyn Fn(&str) -> bool) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for words in readings(text) {
        let mut call: Option<Vec<String>> = None;
        for word in words {
            let name = program(&word);
            if is(&name) {
                found.extend(call.replace(vec![name]));
            } else if let Some(call) = &mut call {
                call.push(word);
            }
        }
        found.extend(call);
    }
    found
}

/// A program and the words that make it one a gate refuses, none for any call of it.
pub type Named<'a> = (&'a str, &'a [&'a str]);

fn names(text: &str, wanted: &[Named]) -> bool {
    wanted.iter().any(|(name, subs)| {
        commands_in(text, &|program| program == *name)
            .iter()
            .any(|call| subs.is_empty() || call[1..].iter().any(|word| subs.iter().any(|sub| word.eq_ignore_ascii_case(sub))))
    })
}

impl Deeper {
    pub fn add(&mut self, more: Deeper) {
        for text in more.texts {
            if !self.texts.contains(&text) {
                self.texts.push(text);
            }
        }
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    /// Whether a call of `wanted` may stand there.
    pub fn names(&self, wanted: &[Named]) -> bool {
        self.texts.iter().any(|text| names(text, wanted))
    }

    /// The calls of the programs `is` accepts by their lower-case [`command_name`]: that name, then the words up to the next
    /// such program.
    pub fn commands(&self, is: &dyn Fn(&str) -> bool) -> Vec<Vec<String>> {
        self.texts.iter().flat_map(|text| commands_in(text, is)).collect()
    }

    /// Every word, in every reading.
    pub fn words(&self) -> Vec<String> {
        self.texts.iter().flat_map(|text| readings(text)).flatten().collect()
    }
}

/// A text a walker with a level count of its own did not read.
impl From<&str> for Deeper {
    fn from(text: &str) -> Deeper {
        Deeper { texts: vec![text.to_string()] }
    }
}

fn walk(text: &str, shell: &str, depth: usize, found: &mut Deeper) {
    let read = segments(text, shell);
    let parts = if read.ambiguous() { vec![text.to_string()] } else { read.parts.into_iter().map(|part| part.text).collect() };
    for part in parts {
        let inner = inner_runs(&part, shell, depth);
        found.add(inner.deeper);
        for run in inner.runs {
            walk(&run.text, run.shell, depth + 1, found);
        }
    }
}

/// Whether a call of `wanted` may stand deeper in `command` than is read, for a gate with no walker of its own.
pub fn runs_deeper(command: &str, shell: &str, wanted: &[Named]) -> bool {
    // An escaped escape at the end of a line becomes a continuation only further in, so such a line is always read.
    if !CONTINUES.iter().any(|mark| continues(command, *mark)) && !names(command, wanted) {
        return false;
    }
    let mut found = Deeper::default();
    walk(command, shell, 0, &mut found);
    found.names(wanted)
}
