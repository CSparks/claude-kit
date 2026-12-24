//! One command's tokens with its redirections taken out, so the file operands a gate reads are the files the command
//! reads (hooks/lib/redirect-operands.mjs). An input redirect names such a file and stays as an operand.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;

static DUPLICATE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]*>&(?:[0-9]+|-)$"));
static OUTPUT_SPLIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[0-9]*|&)>>?$"));
static OUTPUT_ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[0-9]*|&)>>?[^&>]"));
static INPUT_SPLIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]*<$"));
static INPUT_ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]*<([^<&][^\n\r\u{2028}\u{2029}]*)$"));

pub fn without_redirects<S: AsRef<str>>(tokens: &[S]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i].as_ref();
        if DUPLICATE.is_match(t) || OUTPUT_ATTACHED.is_match(t) {
        } else if OUTPUT_SPLIT.is_match(t) {
            i += 1;
        } else if INPUT_SPLIT.is_match(t) {
            if let Some(file) = tokens.get(i + 1) {
                out.push(file.as_ref().to_string());
                i += 1;
            }
        } else {
            out.push(INPUT_ATTACHED.captures(t).and_then(|c| c.get(1)).map_or(t, |file| file.as_str()).to_string());
        }
        i += 1;
    }
    out
}
