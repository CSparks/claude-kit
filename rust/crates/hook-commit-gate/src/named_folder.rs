//! A `git add` or `git commit` names its folder by `-C` and a literal path or is refused: what the shell would make of
//! anything else is not guessed.

mod raw_line;

use kit_shell::lead_command_walk::{command_runs, MAX_NESTING};
use kit_shell::shell_segments::{blind_segments, segments};

use crate::parse::GIT_VALUE_OPTIONS;

const FOLDER_FLAG: &str = "-C";
/// Name a repository apart from its folder; refused with any value.
const REPOSITORY_FLAGS: [&str; 2] = ["--git-dir", "--work-tree"];
const ACTS: [&str; 3] = ["add", "stage", "commit"];
/// Characters the shell may read as more than themselves, and a backslash before what ends a word.
const EXPANDS: [char; 8] = ['$', '`', '*', '?', '[', ']', '{', '}'];
const ESCAPED_ENDS: [&str; 3] = ["\\ ", "\\\"", "\\'"];
/// Brackets inside brackets past this many are read as plain text.
const MOST_BRACKETS: usize = 64;

pub const REFUSAL: &str = "\nBLOCKED: this command runs git add or git commit and names a repository by something other than a literal path after -C, so it cannot be told which one it is for (KIT-T2680). Use -C with the full path written out, no variable, pattern or substitution in it:\n  git -C '<full path>' commit ...\n--git-dir, --work-tree, GIT_DIR and GIT_WORK_TREE are refused with any value. A folder the same command makes: make it in one call and commit in the next. A message that quotes such a command goes in a file: -F <file>. Another git call of the line with such a folder goes in a call of its own.\n";

/// Splits a command into its words, quotes kept. A quoted text, a substitution and a bracketed group are each one word or
/// part of one.
struct Reader<'a> {
    text: &'a [char],
    escape: char,
    /// The texts inside `(...)` and backticks met on the way.
    inner: Vec<String>,
}

impl Reader<'_> {
    fn at(&self, at: usize) -> Option<char> {
        self.text.get(at).copied()
    }

    /// The end of what opened before `at` and closes with `close`.
    fn closed(&mut self, mut at: usize, close: char, depth: usize) -> usize {
        while let Some(c) = self.at(at) {
            if c == close {
                return at + 1;
            }
            let is_plain = match close {
                '\'' => true,
                '`' => c != self.escape,
                '"' => c != self.escape && c != '`' && !(c == '$' && self.at(at + 1) == Some('(')),
                _ => false,
            };
            at = if is_plain { at + 1 } else { self.end_of(at, depth + 1) };
        }
        self.text.len()
    }

    /// The end of the character at `at`, or of what it opens.
    fn end_of(&mut self, at: usize, depth: usize) -> usize {
        let c = self.text[at];
        if c == self.escape {
            return (at + 2).min(self.text.len());
        }
        if depth > MOST_BRACKETS {
            return at + 1;
        }
        let (from, close) = match (c, self.at(at + 1)) {
            ('$', Some('(')) => (at + 2, ')'),
            ('$', Some('{')) => (at + 2, '}'),
            ('(', _) => (at + 1, ')'),
            ('\'' | '"' | '`', _) => (at + 1, c),
            _ => return at + 1,
        };
        let end = self.closed(from, close, depth);
        if [')', '`'].contains(&close) {
            let text: String = self.text[from..end].iter().collect();
            self.inner.push(text.strip_suffix(close).unwrap_or(&text).to_string());
        }
        end
    }

    /// The words of each command, a comment left out.
    fn commands(&mut self) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        let mut words = Vec::new();
        let mut word = String::new();
        let mut at = 0;
        while let Some(c) = self.at(at) {
            if c == self.escape && self.at(at + 1) == Some('\n') {
                at += 2;
            } else if c == '#' && word.is_empty() {
                while self.at(at).is_some_and(|c| c != '\n') {
                    at += 1;
                }
            } else if ['\n', ';', '&', '|'].contains(&c) || c.is_whitespace() {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                if c == '\n' || !c.is_whitespace() {
                    commands.push(std::mem::take(&mut words));
                }
                at += 1;
            } else {
                let end = self.end_of(at, 0);
                word.extend(&self.text[at..end]);
                at = end;
            }
        }
        words.push(word);
        commands.push(words);
        commands
    }
}

fn plain(word: &str) -> String {
    word.replace(['"', '\'', '`'], "")
}

fn is_git(word: &str) -> bool {
    let plain = plain(word).to_lowercase();
    let plain = plain.strip_suffix(".exe").unwrap_or(&plain);
    plain.rsplit(['/', '\\']).next() == Some("git") || plain.replace('\\', "") == "git"
}

/// Whether no shell reads the path as anything else, whatever quotes stand round it.
fn is_literal(path: &str) -> bool {
    let is_quoted = path.starts_with(['"', '\'']);
    let is_escaped = ESCAPED_ENDS.iter().any(|end| path.contains(end));
    !path.contains(EXPANDS) && !is_escaped && (is_quoted || !path.contains('(') && !path.starts_with(['~', '@']))
}

/// Whether the words after a `git` add or commit in a folder not written out.
fn acts_in_unwritten(words: &[String]) -> bool {
    let mut words = words.iter();
    let mut is_unwritten = false;
    while let Some(word) = words.next() {
        let flag = plain(word);
        if !flag.starts_with('-') {
            let sub = flag.replace('\\', "").to_lowercase();
            return is_unwritten && ACTS.contains(&sub.trim_end_matches([')', '}']));
        }
        let takes_next = GIT_VALUE_OPTIONS.contains(&flag.as_str());
        let value = if takes_next { words.next().map_or("", String::as_str) } else { "" };
        is_unwritten |= flag == FOLDER_FLAG && !is_literal(value) || REPOSITORY_FLAGS.iter().any(|name| flag.starts_with(name));
    }
    false
}

fn reads_unwritten(text: &str, shell: &str) -> bool {
    let escape = if shell == "powershell" { '`' } else { '\\' };
    let read = |text: &str| {
        let text: Vec<char> = text.chars().collect();
        let mut reader = Reader { text: &text, escape, inner: Vec::new() };
        let found = reader.commands().iter().any(|words| {
            let mut gits = words.iter().enumerate().filter(|(_, word)| is_git(word));
            gits.any(|(at, _)| acts_in_unwritten(&words[at + 1..]))
        });
        (found, reader.inner)
    };
    let (found, inner) = read(text);
    found || inner.iter().any(|text| read(text).0)
}

fn walk(command: &str, shell: &str, depth: usize) -> bool {
    let read = segments(command, shell);
    if reads_unwritten(&read.text, shell) {
        return true;
    }
    let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
    parts.iter().any(|part| {
        reads_unwritten(&part.text, shell)
            || depth < MAX_NESTING && command_runs(&part.text, shell).iter().any(|run| walk(&run.text, run.shell, depth + 1))
    })
}

/// Whether a command that adds or commits names a repository for git by anything but `-C` and a literal path.
pub fn is_unwritten(command: &str, shell: &str) -> bool {
    let bare = command.replace(['"', '\'', '`', '\\'], "");
    let names = |flag: &&str| bare.contains(*flag);
    let is_named = names(&FOLDER_FLAG) || REPOSITORY_FLAGS.iter().any(names);
    raw_line::is_unwritten(command) || is_named && walk(command, shell, 0)
}

#[cfg(test)]
mod cases;
