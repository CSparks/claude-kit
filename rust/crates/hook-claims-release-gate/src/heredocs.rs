//! The line with the heredocs cut that are not command lines: a body that is only data to its reader, and a script
//! node or python reads or cat or tee writes to script files, which is judged on its own. Any other stays in.

use std::sync::LazyLock;

use kit_shell::data_command::is_data_command;
use regex::Regex;

use crate::entries::{body_runs_entry, pattern, ASSIGNMENT, SCRIPT_FILE, TEST_FILE};

static HEREDOC: LazyLock<Regex> = LazyLock::new(|| pattern(r#"<<-?[ \t]*(?:'([^']*)'|"([^"]*)"|([A-Za-z_]\w*))"#));
static REDIRECT_TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^<])>>?[ \t]*([^\s<>;|&]+)"));
static INTERPRETER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^(?:node(?:js)?|python[\d.]*|pypy[\d.]*|py)(?:\.exe)?$"));

/// The words of the last command on `before`.
fn last_command(before: &str) -> Vec<&str> {
    let segment = before.rsplit([';', '|', '&', '(']).next().unwrap_or("");
    segment.split_whitespace().skip_while(|w| ASSIGNMENT.is_match(w)).collect()
}

/// Whether the heredoc on this opener line is a script its reader may be handed unread.
fn plain_reader(line: &str, at: usize, quoted: bool, body: &str) -> bool {
    if !quoted && body.contains(['$', '`']) {
        return false;
    }
    let words = last_command(&line[..at]);
    let lead = words.first().map_or("", |w| w.rsplit(['/', '\\']).next().unwrap_or(""));
    if INTERPRETER.is_match(lead) {
        return true;
    }
    let tee = lead.eq_ignore_ascii_case("tee");
    if !tee && !lead.eq_ignore_ascii_case("cat") {
        return false;
    }
    let mut targets: Vec<&str> = REDIRECT_TARGET.captures_iter(line).filter_map(|m| m.get(1)).map(|m| m.as_str()).collect();
    if tee {
        targets.extend(words[1..].iter().copied().take_while(|w| !w.starts_with(['<', '>'])).filter(|w| !w.starts_with('-')));
    }
    !targets.is_empty()
        && targets.iter().all(|t| {
            let t = t.trim_matches(['"', '\'']);
            SCRIPT_FILE.is_match(t) && !TEST_FILE.is_match(t)
        })
}

fn outside_quotes(line: &str, at: usize) -> bool {
    let mut quote = None;
    for c in line[..at].chars() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => {}
        }
    }
    quote.is_none()
}

/// Whether the body is only data to its reader: a commit message or a note, with nothing piped on and no script file
/// written from it.
fn data_reader(line: &str, at: usize, quoted: bool, body: &str) -> bool {
    if (!quoted && body.contains(['$', '`'])) || line[at..].contains('|') || line.contains(">(") {
        return false;
    }
    let words = last_command(&line[..at]);
    is_data_command(&words) && !line.split_whitespace().any(|w| SCRIPT_FILE.is_match(w.trim_matches(['"', '\'', '>'])))
}

pub struct Stripped {
    pub text: String,
    /// A heredoc body runs an entry.
    pub hooked: bool,
}

pub fn without_plain_heredocs(command: &str, shell: &str) -> Stripped {
    let mut out = Stripped { text: String::new(), hooked: false };
    let lines: Vec<&str> = command.split('\n').collect();
    let mut kept: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let mut rewritten = line.to_string();
        let mut left_in = Vec::new();
        for opener in HEREDOC.captures_iter(line) {
            let whole = opener.get(0).map_or(0..0, |w| w.range());
            if line[..whole.start].ends_with('<') || !outside_quotes(line, whole.start) {
                continue;
            }
            let delimiter = opener.get(1).or_else(|| opener.get(2)).or_else(|| opener.get(3)).map_or("", |d| d.as_str());
            let quoted = opener.get(3).is_none();
            let tabbed = line[whole.clone()].starts_with("<<-");
            let stop = lines[i..].iter().position(|l| {
                let l = if tabbed { l.trim_start_matches('\t') } else { l };
                l.strip_suffix('\r').unwrap_or(l) == delimiter
            });
            let end = stop.map_or(lines.len(), |n| i + n);
            let next = (end + 1).min(lines.len());
            let body = lines[i..end].join("\n");
            if stop.is_some() && data_reader(line, whole.start, quoted, &body) {
                rewritten = rewritten.replacen(&line[whole], "", 1);
            } else {
                let is_script = stop.is_some() && plain_reader(line, whole.start, quoted, &body);
                out.hooked |= body_runs_entry(&body, shell, is_script);
                if is_script {
                    rewritten = rewritten.replacen(&line[whole], "", 1);
                } else {
                    left_in.extend(lines[i..next].iter().map(|l| l.to_string()));
                }
            }
            i = next;
        }
        kept.push(rewritten);
        kept.append(&mut left_in);
    }
    out.text = kept.join("\n");
    out
}
