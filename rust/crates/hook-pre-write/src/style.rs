//! Preprocessor stylesheets have variables, so a literal repeated across one should be a token. Same check id as
//! magic numbers.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

use crate::lines::MAX_SHOWN;
use crate::report::Finding;

const REPEATED: usize = 3;
const AT_KEYWORDS: &str = "media import include if else each for while mixin function return use forward content extend supports keyframes charset namespace font-face page warn error debug at-root apply layer container property";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static COMMENT: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*(//|\*|/\*)"));
static SCSS_VAR: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*(\$[A-Za-z0-9_-]+|--[A-Za-z0-9_-]+)\s*:"));
static STYLUS_VAR: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*[A-Za-z0-9_-]+\s*=\s*[^=]"));
static LESS_VAR: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*@([A-Za-z0-9_-]+)\s*:"));
static LOGIC: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*@(if|else|while|for|return|function)(?-u:\b)"));
static LOGIC_NUMBER: LazyLock<Regex> = LazyLock::new(|| rx(r"[^A-Za-z0-9_.#-][0-9]"));
static COLOR: LazyLock<Regex> = LazyLock::new(|| rx(r"#[0-9a-fA-F]{3,8}(?-u:\b)"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| rx(r#""[^"]*"|'[^']*'"#));
static NUMBER: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?<![A-Za-z0-9_.$@#-])([0-9]+(?:\.[0-9]+)?)(px|em|rem|%|vh|vw|vmin|vmax|ms|deg|fr|pt|ch|ex|rad|turn)?").expect("a fixed pattern")
});

fn declares_variable(line: &str, ext: &str) -> bool {
    SCSS_VAR.is_match(line)
        || (ext == "styl" && STYLUS_VAR.is_match(line))
        || LESS_VAR.captures(line).is_some_and(|m| !AT_KEYWORDS.split(' ').any(|word| m[1].eq_ignore_ascii_case(word)))
}

fn tokens(line: &str) -> Vec<String> {
    let mut found: Vec<String> = COLOR.find_iter(line).map(|m| m.as_str().to_lowercase()).collect();
    let bare = QUOTED.replace_all(&COLOR.replace_all(line, ""), "").into_owned();
    for m in NUMBER.captures_iter(&bare).flatten() {
        let number = m.get(1).map_or("", |g| g.as_str());
        if number != "0" && number != "1" {
            found.push(format!("{number}{}", m.get(2).map_or("", |g| g.as_str())));
        }
    }
    found
}

pub fn check(content: &str, ext: &str, skip: &dyn Fn(usize) -> bool) -> (Vec<Finding>, Vec<Finding>) {
    // (token, uses, first line), in the order first seen.
    let mut counts: Vec<(String, usize, usize)> = Vec::new();
    let mut warnings = Vec::new();
    for (i, line) in content.split('\n').enumerate() {
        if COMMENT.is_match(line) || skip(i + 1) {
            continue;
        }
        if LOGIC.is_match(line) && LOGIC_NUMBER.is_match(line) && warnings.len() < MAX_SHOWN {
            warnings.push(Finding::new("magic-numbers", format!("Literal in stylesheet logic (extract a variable):\n{}: {}", i + 1, jstext::trim(line))));
        }
        if declares_variable(line, ext) {
            continue;
        }
        for token in tokens(line) {
            match counts.iter_mut().find(|(known, _, _)| *known == token) {
                Some((_, uses, _)) => *uses += 1,
                None => counts.push((token, 1, i + 1)),
            }
        }
    }
    counts.retain(|(_, uses, _)| *uses >= REPEATED);
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    let listed: Vec<String> = counts.iter().take(MAX_SHOWN).map(|(token, uses, first)| format!("  {token} used {uses}× (first at line {first})")).collect();
    let violations = (!listed.is_empty())
        .then(|| Finding::new("magic-numbers", format!("Repeated literals — extract a variable/token (spacing, color, breakpoint):\n{}", listed.join("\n"))))
        .into_iter()
        .collect();
    (violations, warnings)
}
