//! The one exemption of this crate's checks: a line that only prints or reads, told by its shape. Each step is a bare
//! command of a closed list, and outside single quotes none of its text can run, assign, redirect or expand anything.
//! A line of any other shape is judged in full.

use std::sync::LazyLock;

use kit_shell::shell_segments::{is_wholly_quoted, shell_tokens, unquote_spans, Segment, Segments};
use regex::Regex;

pub const PRINTING: [&str; 6] = ["echo", "printf", "q", "t", "cap", "rem"];
/// Programs that store or print their arguments and run none.
const DATA_PROGRAMS: [&str; 6] = ["echo", "printf", "t", "cap", "rem", "gate-strictness"];
const MESSAGE_OPTIONS: [&str; 3] = ["-m", "-am", "--message"];
const COMMIT_OPTIONS: [&str; 5] = ["-q", "--quiet", "-a", "--all", "--"];
const SIMPLE_JOINS: [&str; 3] = ["start", ";", "&&"];
const READING: [&str; 7] = ["cd", "cut", "grep", "head", "tail", "tr", "wc"];
/// What may stand before a step.
const JOINS: [&str; 6] = ["start",";", "&&", "||", "|", "\n"];
/// No plain step holds one of these outside single quotes. `#` and `\` can hide where a quote begins.
const ACTIVE: [char; 16] = ['(', ')', '{', '}', '[', ']', '$', '`', '<', '>', '=', '@', '&', '#', '\\', '\n'];
/// PowerShell reads these as quotes.
const TYPOGRAPHIC_QUOTES: [char; 8] = ['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}', '\u{201c}', '\u{201d}', '\u{201e}', '\u{201f}'];
/// The folder of the main thread's stamps, which no plain step opens.
const STAMPS: &str = "claims-stamps";
/// The searches of `q` that stay in the indexed projects, and the options with which `q`, `t` and `cap` open a named file.
const INDEX_SEARCHES: [&str; 4] = ["code", "sym", "file", "fts"];
const FILE_OPTIONS: [&str; 5] = ["--dir", "--file", "--draft", "--root", "-F"];

static NO_FILE_REDIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9]?>&[12](?:\s|$)|[0-9&]?>\s*/dev/null(?:\s|$)").unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// Whether the text outside single quotes is free of [`ACTIVE`] marks and every quote is closed.
fn is_inert(text: &str) -> bool {
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some('\'') if c != '\'' => {}
            Some(open) if c == open => quote = None,
            _ if ACTIVE.contains(&c) || TYPOGRAPHIC_QUOTES.contains(&c) => return false,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            _ => {}
        }
    }
    quote.is_none()
}

fn may_open_a_file(tokens: &[String]) -> bool {
    let takes_file = || tokens.iter().any(|token| FILE_OPTIONS.iter().any(|option| unquote_spans(token).starts_with(option)));
    match tokens[0].as_str() {
        "echo" | "printf" | "rem" => false,
        "q" => takes_file() || !tokens.get(1).is_some_and(|verb| INDEX_SEARCHES.contains(&verb.as_str())),
        "t" | "cap" => takes_file(),
        _ => true,
    }
}

fn names_stamps(text: &str) -> bool {
    text.replace(['"', '\''], "").to_lowercase().contains(STAMPS)
}

/// The tokens of a step of plain shape, whatever its command.
fn plain_tokens(step: &Segment) -> Option<Vec<String>> {
    let text = NO_FILE_REDIRECT.replace_all(&step.text, " ");
    let text = text.trim();
    (JOINS.contains(&step.after) && is_inert(text)).then(|| shell_tokens(text)).filter(|tokens| !tokens.is_empty())
}

/// One quoted argument of several words with nothing in it for the shell to expand and no other quote PowerShell ends it at.
fn is_quoted_text(token: &str) -> bool {
    let single = token.starts_with('\'');
    is_wholly_quoted(token) && token.contains(char::is_whitespace) && !token.contains(TYPOGRAPHIC_QUOTES) && (single || !token.contains(['$', '`', '\\']))
}

/// A `git commit` with nothing but plain options, paths and quoted messages.
fn is_message_commit(tokens: &[String]) -> bool {
    let takes_message = |word: &str| MESSAGE_OPTIONS.contains(&word);
    tokens.get(1).is_some_and(|verb| verb == "commit")
        && tokens.windows(2).skip(1).all(|pair| {
            let (before, word) = (pair[0].as_str(), pair[1].as_str());
            match is_quoted_text(word) {
                true => takes_message(before),
                false => takes_message(word) || COMMIT_OPTIONS.contains(&word) || !word.starts_with(['-', '"', '\'']),
            }
        })
}

/// Whether the line is made of simple commands of [`DATA_PROGRAMS`], message commits and `cd`, joined by `;` or `&&`, and
/// `names` something only inside quoted text one of the first two takes. A program is known by its bare name alone.
pub fn names_as_data(line: &Segments, names: fn(&str) -> bool) -> bool {
    let is_data = |step: &Segment| {
        let text = NO_FILE_REDIRECT.replace_all(&step.text, " ");
        let tokens = shell_tokens(text.trim());
        let (quoted, bare): (Vec<&String>, Vec<&String>) = tokens.iter().partition(|token| is_quoted_text(token));
        let takes_text = match tokens.first().map_or("", String::as_str) {
            "cd" => false,
            "git" if is_message_commit(&tokens) => true,
            name if DATA_PROGRAMS.contains(&name) => true,
            _ => return false,
        };
        SIMPLE_JOINS.contains(&step.after)
            && bare.iter().all(|token| is_inert(token) && !names(token))
            && (takes_text || !quoted.iter().any(|token| names(token)))
    };
    !line.ambiguous() && !line.parts.is_empty() && line.parts.iter().all(is_data)
}

/// The whole line is one step that prints.
pub fn prints(line: &Segments) -> bool {
    let [only] = line.parts.as_slice() else { return false };
    !line.ambiguous() && plain_tokens(only).is_some_and(|tokens| PRINTING.contains(&tokens[0].as_str()))
}

/// Every step of the line prints or reads and opens nothing in the folder of the stamps, or is a commit whose words name
/// none of `kept`.
pub fn prints_or_reads(line: &Segments, kept: &[&str]) -> bool {
    let plain = |step: &Segment| {
        plain_tokens(step).is_some_and(|tokens| match tokens[0].as_str() {
            "git" => tokens.get(1).is_some_and(|verb| verb == "commit") && !kept.iter().any(|word| step.text.to_lowercase().contains(&word.to_lowercase())),
            name => (PRINTING.contains(&name) || READING.contains(&name)) && !(names_stamps(&step.text) && may_open_a_file(&tokens)),
        })
    };
    !line.ambiguous() && !line.parts.is_empty() && line.parts.iter().all(plain)
}
