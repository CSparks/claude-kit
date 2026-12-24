//! The commands a shell line may run, read from the start of each piece, and the line with data arguments emptied.
//! The line is cut on every operator whatever the quoting, so a command hidden behind an escaped quote leads its piece.

use std::borrow::Cow;

use crate::continued_lines::join_continued;
use crate::data_command::{is_data_command, is_env_assignment, is_inline_code};
use crate::js;
use crate::shell_options::unescaped;
use crate::shell_segments::{blind_segments, segments, Segment};

const CONTROL_WORDS: &[&str] = &["do", "then", "else", "elif", "if", "while", "until", "!", "{", "("];
/// Words that run the command after them, skipped with the control words.
const SKIP_RUNNERS: &[&str] = &["time", "sudo", "command", "exec", "nohup", "env"];

fn one_of(word: &str, names: &[&str]) -> bool {
    names.iter().any(|name| word.eq_ignore_ascii_case(name))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLead {
    /// Lower-case basename of the command word.
    pub tool: String,
    pub args: Vec<String>,
}

fn name(word: &str) -> String {
    let word = word.trim_start_matches(['(', '{', '`', '$']);
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    let word = word.strip_suffix(['"', '\'']).unwrap_or(word);
    word.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase()
}

/// The command a word names with its quotes and escapes resolved: a plain name only, from quotes that pair up.
fn second_reading(word: &str) -> Option<String> {
    let paired = ['"', '\''].iter().all(|&quote| word.matches(quote).count() % 2 == 0);
    let plain = name(&unescaped(word)?);
    let named = !plain.is_empty() && plain.chars().all(|c| c.is_alphanumeric() || "._-".contains(c));
    (paired && named).then_some(plain)
}

/// Each quoted span emptied, a double-quoted one with a substitution kept.
fn blank_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let close = if c == '"' || c == '\'' { text[at + 1..].find(c) } else { None };
        let Some(close) = close else {
            out.push(c);
            at += c.len_utf8();
            continue;
        };
        let end = at + close + 2;
        let span = &text[at..end];
        if c == '"' && (span.contains("$(") || span.contains('`')) {
            out.push_str(span);
        } else {
            out.push(c);
            out.push(c);
        }
        at = end;
    }
    out
}

fn words(text: &str) -> Vec<&str> {
    js::split_space(text).collect()
}

/// The command text with its quoted arguments emptied when every command on the line takes text as data.
pub fn without_data_arguments(cmd: &str) -> String {
    let parts = segments(cmd, "");
    if parts.ambiguous() {
        return parts.text;
    }
    let all_data = parts.parts.iter().all(|p| {
        let words = words(&p.text);
        words.is_empty() || is_data_command(&words)
    });
    if all_data { blank_quotes(&parts.text) } else { parts.text }
}

/// One segment's text with its quoted arguments emptied when its command takes text as data.
pub fn data_blanked(text: &str) -> String {
    let words = words(text);
    let from = words.iter().position(|w| !one_of(w, CONTROL_WORDS)).unwrap_or(words.len());
    if is_data_command(&words[from..]) { blank_quotes(text) } else { text.to_string() }
}

/// The pieces rejoined on their operators, each rewritten by `piece`; an ambiguous line is returned unchanged.
fn rejoined(cmd: &str, piece: impl Fn(&str) -> String) -> String {
    let parts = segments(cmd, "");
    if parts.ambiguous() {
        return parts.text;
    }
    let join = |p: &Segment| format!("{}{}", if p.after == "start" { "" } else { p.after }, piece(&p.text));
    parts.parts.iter().map(join).collect()
}

/// The command with the quoted arguments of each data-taking segment emptied, whatever the other segments are.
pub fn without_data_segment_arguments(cmd: &str) -> String {
    rejoined(cmd, data_blanked)
}

/// The command with the quoted arguments of an inline-code interpreter (`node -e`, `python -c`) emptied.
pub fn without_inline_code(cmd: &str) -> String {
    rejoined(cmd, |text| if is_inline_code(&words(text)) { blank_quotes(text) } else { text.to_string() })
}

/// Every command a line may run. `xargs` lists every later word as a lead, since its option values are not parsed.
pub fn command_leads(cmd: &str) -> Vec<CommandLead> {
    let mut leads = written_leads(cmd);
    // The shell is unnamed, so continued lines are read both ways and only add leads.
    for shell in ["bash", "powershell"] {
        if let Cow::Owned(joined) = join_continued(cmd, shell).text {
            let more: Vec<_> = written_leads(&joined).into_iter().filter(|lead| !leads.contains(lead)).collect();
            leads.extend(more);
        }
    }
    leads
}

fn written_leads(cmd: &str) -> Vec<CommandLead> {
    let mut leads = Vec::new();
    for segment in blind_segments(cmd) {
        let words = words(&segment.text);
        let at = words
            .iter()
            .position(|w| !is_env_assignment(w) && !one_of(w, CONTROL_WORDS) && !one_of(w, SKIP_RUNNERS));
        let Some(at) = at else { continue };
        let lead = |k: usize, tool: String| CommandLead {
            tool,
            args: words[k + 1..].iter().map(|w| w.to_string()).collect(),
        };
        let tool = name(words[at]);
        if tool == "xargs" {
            leads.extend((at + 1..words.len()).map(|k| lead(k, name(words[k]))));
        } else {
            // `r\m` may be `rm`: both readings lead.
            let escaped = second_reading(words[at]).filter(|plain| *plain != tool);
            leads.push(lead(at, tool));
            leads.extend(escaped.map(|plain| lead(at, plain)));
        }
    }
    leads
}
