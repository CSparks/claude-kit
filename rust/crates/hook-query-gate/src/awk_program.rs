//! The program text and file operands of an awk-family call, and the regex its patterns select lines by
//! (hooks/lib/awk-program.mjs).

use std::sync::LazyLock;

use regex::Regex;

use crate::text::{pattern, unquote};

static AWK_FAMILY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:awk|gawk|mawk|nawk)$"));
static VALUE_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-[Fv]|--field-separator|--assign)$"));
static PROGRAM_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*f$|^--file(?-u:\b)|^-f"));
static STRING: LazyLock<Regex> = LazyLock::new(|| pattern(r#""(?:[^"\\]|\\{DOT})*""#));
static REGEX_LITERAL: LazyLock<Regex> = LazyLock::new(|| pattern(r"/((?:[^/\\\n]|\\{DOT})+)/"));

/// `awk` for any name that runs an awk program, else the name unchanged.
pub fn awk_tool(name: String) -> String {
    if AWK_FAMILY.is_match(&name) { "awk".to_string() } else { name }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AwkArgs {
    pub program: String,
    pub files: Vec<String>,
}

/// None when the program comes from a file (`-f`).
pub fn awk_args(argv: &[String]) -> Option<AwkArgs> {
    let mut positionals = Vec::new();
    let mut flags_ended = false;
    let mut words = argv.iter();
    while let Some(a) = words.next() {
        if !flags_ended && a == "--" {
            flags_ended = true;
        } else if flags_ended || !a.starts_with('-') || a == "-" {
            positionals.push(unquote(a).to_string());
        } else if PROGRAM_FILE.is_match(a) {
            return None;
        } else if VALUE_FLAG.is_match(a) {
            words.next();
        }
    }
    let program = if positionals.is_empty() { String::new() } else { positionals.remove(0) };
    Some(AwkArgs { program, files: positionals })
}

/// The program with its string literals and every brace-balanced action removed: what is left is its patterns.
fn pattern_text(program: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in STRING.replace_all(program, "\"\"").chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The first regex a pattern, outside every action, matches lines by.
pub fn awk_regex(program: &str) -> Option<String> {
    REGEX_LITERAL.captures(&pattern_text(program)).map(|c| c[1].to_string())
}
