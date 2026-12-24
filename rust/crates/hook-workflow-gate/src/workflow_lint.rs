//! Lint of a Workflow script (hooks/lib/workflow-lint.mjs): every `agent()` call names its model and carries a label that
//! starts with a bracketed model tag. Comments and string bodies are masked first, so `agent(` inside a prompt is no call;
//! the call's parentheses are then balanced and its argument text read. The mask keeps every byte offset of the script.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::code_mask::{code_mask, MAX_NESTING};

fn pattern(text: &str) -> Regex {
    // `<s>` is JavaScript's `\s`; `<lead>` is that class with `{` and `,` added.
    let text = text.replace("<s>", r"[[\s\x{feff}]--\x{85}]").replace("<lead>", r"[[\s\x{feff}\{,]--\x{85}]");
    Regex::new(&text).expect("a fixed pattern")
}

static ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:\[allow-unlabelled-workflow:)<s>*[^<s>][^\]]*\]"));
static CALL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^0-9A-Za-z_.$])agent<s>*\("));
static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"agent<s>*\("));
static MODEL_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|<lead>)model<s>*:"));
static LABEL_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|<lead>)label<s>*:<s>*"));

const LABEL_NEEDED: &str = "label starting with a bracketed model tag, e.g. label: '[Sonnet 5.5] ...'";
const SPREAD_NOTE: &str = "(options are spread: write model and label literally in the call)";
const TOO_DEEP: &str = "template literals nest too deep to read, so no agent() call in them can be checked";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub problem: String,
}

/// True when the script holds an inline `[allow-unlabelled-workflow: reason]`.
pub fn has_escape(script: &str) -> bool {
    ESCAPE.is_match(script)
}

/// Every call either reading of the script finds wanting, in script order: the JavaScript twin's, then the one of
/// [`code_mask`], which adds calls the first one loses.
pub fn lint_workflow_script(script: &str) -> Vec<Problem> {
    let masked = mask(script);
    let mut found: BTreeMap<usize, Problem> =
        CALL.find_iter(&masked).filter_map(|call| check_call(script, &masked, call.end() - 1)).collect();
    let Some(code) = code_mask(script) else {
        found.entry(0).or_insert_with(|| Problem { line: 1, problem: TOO_DEEP.to_string() });
        return found.into_values().collect();
    };
    // No character before `agent` is consumed, so `agent(agent(` is two calls.
    let opens = NAME.find_iter(&code).filter(|call| !code[..call.start()].ends_with(|c: char| c.is_ascii_alphanumeric() || "_.$".contains(c)));
    for (open, problem) in opens.filter_map(|call| check_call(script, &code, call.end() - 1)) {
        found.entry(open).or_insert(problem);
    }
    found.into_values().collect()
}

/// What the call whose `(` is at byte `open` lacks, with that position.
fn check_call(script: &str, masked: &str, open: usize) -> Option<(usize, Problem)> {
    let line = script.as_bytes()[..open].iter().filter(|&&byte| byte == b'\n').count() + 1;
    let Some(close) = close_paren(masked, open) else {
        return Some((open, Problem { line, problem: "unbalanced agent( call".to_string() }));
    };
    let args = &masked[open + 1..close];
    let mut missing = Vec::new();
    if !MODEL_KEY.is_match(args) {
        missing.push("model");
    }
    if !label_starts_with_tag(script, args, open + 1) {
        missing.push(LABEL_NEEDED);
    }
    if args.contains("...") && !missing.is_empty() {
        missing.push(SPREAD_NOTE);
    }
    (!missing.is_empty()).then(|| (open, Problem { line, problem: format!("agent() needs {}", missing.join(" and ")) }))
}

/// The byte of the `)` closing the `(` at `open`.
fn close_paren(masked: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, byte) in masked.bytes().enumerate().skip(open) {
        if byte == b'(' {
            depth += 1;
        } else if byte == b')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

/// True when the call's label value is a literal string or template starting with `[`.
fn label_starts_with_tag(script: &str, args: &str, args_start: usize) -> bool {
    let original = script.as_bytes();
    LABEL_KEY.find_iter(args).any(|key| {
        let value = args_start + key.end();
        matches!(original.get(value), Some(b'"' | b'\'' | b'`')) && original.get(value + 1) == Some(&b'[')
    })
}

/// The script with comment text and string and template bodies replaced by `x`, byte for byte, line ends kept.
fn mask(script: &str) -> String {
    let src = script.as_bytes();
    let mut out = src.to_vec();
    let mut fill = |from: usize, to: usize| {
        for byte in out.iter_mut().take(to).skip(from) {
            if *byte != b'\n' {
                *byte = b'x';
            }
        }
    };
    let mut i = 0;
    while i < src.len() {
        match (src[i], src.get(i + 1)) {
            (b'/', Some(b'/')) => {
                let stop = src[i..].iter().position(|&byte| byte == b'\n').map_or(src.len(), |found| i + found);
                fill(i, stop);
                i = stop;
            }
            (b'/', Some(b'*')) => {
                let stop = src[i + 2..].windows(2).position(|pair| pair == b"*/").map_or(src.len(), |found| i + 2 + found + 2);
                fill(i, stop);
                i = stop;
            }
            (b'"' | b'\'', _) => {
                let end = quoted(src, i);
                fill(i + 1, end);
                i = end + 1;
            }
            (b'`', _) => {
                let end = template(script, i, 0);
                fill(i + 1, end);
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).expect("whole characters are replaced")
}

/// Where the string opened at `start` ends: its quote, the line end or past the text.
fn quoted(src: &[u8], start: usize) -> usize {
    let quote = src[start];
    let mut i = start + 1;
    while i < src.len() && src[i] != quote && src[i] != b'\n' {
        i += if src[i] == b'\\' { 2 } else { 1 };
    }
    i
}

/// The closing backtick of the template opened at `start`; the last character when none closes it.
fn template(script: &str, start: usize, nesting: usize) -> usize {
    let src = script.as_bytes();
    if nesting > MAX_NESTING {
        return src.len();
    }
    let mut i = start + 1;
    while i < src.len() {
        if src[i] == b'\\' {
            i += 2;
        } else if src[i] == b'`' {
            return i;
        } else if src[i] == b'$' && src.get(i + 1) == Some(&b'{') {
            i = expression(script, i + 2, nesting) + 1;
        } else {
            i += 1;
        }
    }
    script.char_indices().next_back().map_or(0, |(at, _)| at)
}

/// The `}` closing the interpolation whose code starts at `start`.
fn expression(script: &str, start: usize, nesting: usize) -> usize {
    let src = script.as_bytes();
    let mut depth = 1usize;
    let mut i = start;
    while i < src.len() && depth > 0 {
        match src[i] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b'`' => i = template(script, i, nesting + 1),
            b'"' | b'\'' => i = quoted(src, i),
            _ => {}
        }
        if depth > 0 {
            i += 1;
        }
    }
    i
}
