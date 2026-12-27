//! Runs of the same or near-same output line folded into one line with a count (scripts/broker/collapse-repeats.mjs).

use std::sync::LazyLock;

use kit_base::jstext;
use kit_shell::js::SPACE_CLASS;
use regex::Regex;

pub const MIN_RUN: usize = 3;

static CARGO_VERB: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(
        r"^[{s}]*(Compiling|Checking|Fresh|Downloading|Downloaded|Building|Updating|Blocking|Locking|Documenting|Running)(?-u:\b)[{s}]*([^\n\r\x{{2028}}\x{{2029}}]*)$"
    ))
});
static SIGNAL: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    let dot = r"[^\n\r\x{2028}\x{2029}]";
    pattern(&format!(
        r"(?i:^[{s}]*(error|fatal|thread '{dot}*' panicked|assertion|---- {dot}* stdout ----)|panicked at|(?-u:\b)FAILED(?-u:\b))"
    ))
});
static HEX: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i:0x[0-9a-f]+)"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"[0-9]+(\.[0-9]+)?"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

/// A line that reports a failure, which is never folded.
pub fn is_signal(line: &str) -> bool {
    !CARGO_VERB.is_match(line) && SIGNAL.is_match(line)
}

/// What "near-same" means: the cargo verb, else the line with hex and decimal numbers ignored.
pub fn normalize_key(line: &str) -> String {
    if let Some(verb) = CARGO_VERB.captures(line) {
        return verb[1].to_string();
    }
    let hexless = HEX.replace_all(jstext::trim(line), "#");
    NUMBER.replace_all(&hexless, "#").into_owned()
}

fn fold(run: &[&str]) -> String {
    let Some(verb) = CARGO_VERB.captures(run[0]) else { return format!("{} (repeated {}×)", run[0], run.len()) };
    let last = CARGO_VERB.captures(run[run.len() - 1]);
    let tail = last.as_ref().and_then(|c| c.get(2)).map_or("", |m| m.as_str());
    format!("{} ×{} (last: {tail})", &verb[1], run.len())
}

/// The lines with each run of at least `min` near-same lines folded into one.
pub fn collapse_repeats(lines: &[&str], min: usize) -> Vec<String> {
    fn close(out: &mut Vec<String>, run: &mut Vec<&str>, min: usize) {
        if !run.is_empty() && run.len() >= min {
            out.push(fold(run));
        } else {
            out.extend(run.iter().map(|l| l.to_string()));
        }
        run.clear();
    }
    let mut out = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    let mut run_key = None;
    for &line in lines {
        let key = (!jstext::trim(line).is_empty() && !is_signal(line)).then(|| normalize_key(line));
        if key.is_some() && run_key == key {
            run.push(line);
            continue;
        }
        close(&mut out, &mut run, min);
        if key.is_some() {
            run.push(line);
        } else {
            out.push(line.to_string());
        }
        run_key = key;
    }
    close(&mut out, &mut run, min);
    out
}
