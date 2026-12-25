//! The shell functions a command defines whose arguments are only data: a call such as `run copy "tests/x.cpp"` gives such
//! a function a label and a name, and neither is a command.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::Word;
use crate::js;
use crate::shell_segments::blind_segments;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(
        r"(?:^|[;&|{{}}()\n])[{s}]*(?:function[{s}]+([A-Za-z_][A-Za-z0-9_:.-]*)[{s}]*(?:\([{s}]*\))?|([A-Za-z_][A-Za-z0-9_:.-]*)[{s}]*\([{s}]*\))[{s}]*\{{"
    ))
});
/// Matched against the lower-cased body.
static FORWARDS: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(
        r"\$@|\$\*|\$\{{[@*]|(?-u:\b)eval(?-u:\b)|(?-u:\b)(?:ba|z|da|k)?sh[{s}]+-[a-z0-9_]*c(?-u:\b)|(?-u:\b)xargs(?-u:\b)|\$args(?-u:\b)|@args(?-u:\b)|(?-u:\b)iex(?-u:\b)|invoke-expression"
    ))
});
/// Matched against the lower-cased segment.
static EXPANSION_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(
        r#"^(?:(?:[a-z_][a-z0-9_]*=[^{s}]*|do|then|else|elif|while|until|if|!|time|command|exec|env|\{{|\()[{s}]+)*["']?\$"#
    ))
});
static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static DEFINES_ITSELF: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[{}]*[({{]", js::SPACE_CLASS)));

fn body_from(text: &str, start: usize) -> &str {
    let mut depth = 1;
    for (i, c) in text[start..].char_indices() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return &text[start..start + i];
            }
        }
    }
    &text[start..]
}

fn runs_an_argument(body: &str) -> bool {
    FORWARDS.is_match(&body.to_ascii_lowercase())
        || blind_segments(body).iter().any(|seg| EXPANSION_LEAD.is_match(&js::trim(&seg.text).to_ascii_lowercase()))
}

pub fn inert_argument_functions(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for found in DEFINITION.captures_iter(text) {
        let (Some(whole), Some(name)) = (found.get(0), found.get(1).or_else(|| found.get(2))) else { continue };
        if runs_an_argument(body_from(text, whole.end())) {
            names.remove(name.as_str());
        } else {
            names.insert(name.as_str().to_string());
        }
    }
    names
}

/// True when the segment's command word (past env assignments and control words) is a name in `names` and the segment is a
/// call, not another definition of it.
pub fn is_function_call(words: &[Word], text: &str, names: &BTreeSet<String>) -> bool {
    if names.is_empty() {
        return false;
    }
    let control = |w: &str| matches!(w, "do" | "then" | "else" | "elif" | "while" | "until" | "if" | "!");
    let Some(lead) = words.iter().find(|word| !ENV_ASSIGN.is_match(&word.w) && !control(&word.w)) else { return false };
    let after = lead.at + lead.w.encode_utf16().count();
    let units = js::units(text);
    names.contains(&lead.w) && !DEFINES_ITSELF.is_match(&js::string(js::slice(&units, after, units.len())))
}
