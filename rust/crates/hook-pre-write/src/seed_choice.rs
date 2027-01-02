//! On a RapidGame project an asset varies only through its declared dials (hooks/lib/seed-choice-gate.mjs): a mesh
//! script that rolls a size, part or colour from the seed hides a choice no dial can set. A warning, never a block.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::dispatch::framework_scope::consumes_framework;
use regex::Regex;

use crate::lines::MAX_SHOWN;

const ROLL: &str = "pick|chance|below";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static SEED_NAME: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)(?-u:\b)[A-Za-z0-9_]*seed(?-u:\b)"));
static RNG_CALL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?-u:\b)rng\s*\("));
static INLINE_ROLL: LazyLock<Regex> = LazyLock::new(|| rx(&format!(r"^\s*\.\s*(?:{ROLL})\s*\(")));
static BINDING: LazyLock<Regex> = LazyLock::new(|| rx(r"(?:(?-u:\b)let\s+)?(?-u:\b)([A-Za-z_][A-Za-z0-9_]*)\s*=\s*$"));
static LABEL: LazyLock<Regex> = LazyLock::new(|| rx(r#"(?-u:\b)label\s*[:=]\s*"((?:[^"\\\n]|\\.)*)""#));
static ZERO_IS_SEED: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)(?<![A-Za-z0-9_.])0\s*(?:=|:|is|means)?\s*(?:(?:by|from)\s+(?:the\s+)?)?seed(?:ed)?(?![A-Za-z0-9_])").expect("a fixed pattern")
});

/// The source with comments blanked, and with `strings` the string contents too; newlines stay.
fn blanked(source: &str, strings: bool) -> String {
    let src: Vec<char> = source.chars().collect();
    let mut out = src.clone();
    let mut blank = |i: usize| {
        if let Some(c) = out.get_mut(i).filter(|c| **c != '\n') {
            *c = ' ';
        }
    };
    let n = src.len();
    let mut i = 0;
    while i < n {
        let c = src[i];
        if matches!(c, '"' | '\'' | '`') {
            i += 1;
            while i < n && src[i] != c {
                if src[i] == '\\' {
                    if strings {
                        blank(i);
                        blank(i + 1);
                    }
                    i += 1;
                } else if strings {
                    blank(i);
                }
                i += 1;
            }
            i += 1;
        } else if c == '/' && src.get(i + 1) == Some(&'/') {
            while i < n && src[i] != '\n' {
                blank(i);
                i += 1;
            }
        } else if c == '/' && src.get(i + 1) == Some(&'*') {
            let stop = (i + 2..n).find(|&k| src[k] == '*' && src.get(k + 1) == Some(&'/')).map_or(n, |k| k + 2);
            while i < stop {
                blank(i);
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out.into_iter().collect()
}

/// The index after the bracket closing the block `from` sits in, or the end of the code.
fn close_of(code: &str, from: usize, open: char, close: char) -> usize {
    let mut depth = 0usize;
    for (i, c) in code[from..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return from + i + 1;
            }
            depth -= 1;
        }
    }
    code.len()
}

/// Offsets of each roll on a generator built from a seed, with the offset of the generator's construction.
fn seeded_rolls(code: &str) -> Vec<(usize, usize)> {
    let mut rolls: Vec<(usize, usize)> = Vec::new();
    for call in RNG_CALL.find_iter(code) {
        let after = close_of(code, call.end(), '(', ')');
        if !SEED_NAME.is_match(code.get(call.end()..after.saturating_sub(1)).unwrap_or("")) {
            continue;
        }
        if INLINE_ROLL.is_match(&code[after..]) {
            rolls.push((call.start(), call.start()));
            continue;
        }
        let Some(name) = BINDING.captures(&code[..call.start()]).and_then(|m| m.get(1)) else { continue };
        let name = name.as_str();
        let mut scope = &code[after..close_of(code, after, '{', '}')];
        if let Some(shadow) = rx(&format!(r"(?-u:\b)let\s+{name}(?-u:\b)")).find(scope) {
            scope = &scope[..shadow.start()];
        }
        let Ok(roll) = fancy_regex::Regex::new(&format!(r"(?<![A-Za-z0-9_.]){name}\s*\.\s*(?:{ROLL})\s*\(")) else { continue };
        rolls.extend(roll.find_iter(scope).flatten().map(|m| (after + m.start(), call.start())));
    }
    rolls
}

struct Choice {
    roll: bool,
    line: usize,
    /// The line that binds the seeded generator.
    from: usize,
    text: String,
}

fn choices(source: &str) -> Vec<Choice> {
    let text = source.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let line_of = |code: &str, at: usize| code[..at].matches('\n').count() + 1;
    let mut found: Vec<Choice> = Vec::new();
    let mut add = |roll: bool, line: usize, from: usize| {
        if !found.iter().any(|c| c.roll == roll && c.line == line) {
            found.push(Choice { roll, line, from, text: jstext::trim(lines[line - 1]).to_string() });
        }
    };
    let code = blanked(&text, true);
    for (at, from) in seeded_rolls(&code) {
        add(true, line_of(&code, at), line_of(&code, from));
    }
    let commentless = blanked(&text, false);
    for label in LABEL.captures_iter(&commentless) {
        if ZERO_IS_SEED.is_match(&label[1]).unwrap_or(false) {
            let line = line_of(&commentless, label.get(0).map_or(0, |m| m.start()));
            add(false, line, line);
        }
    }
    found.sort_by_key(|c| c.line);
    found
}

pub struct Written<'a> {
    pub file: &'a str,
    pub root: &'a str,
    pub kit_root: &'a str,
    /// The file after the write.
    pub text: &'a str,
    pub fragment: &'a str,
    /// The 0-based line the fragment starts at; `None`: every line counts.
    pub offset: Option<usize>,
}

/// The warning for the lines this write made, empty when there is none. `skip(n)`: the fragment's line n is excluded.
pub fn warning(written: &Written, skip: &dyn Fn(usize) -> bool) -> String {
    let Written { file, root, kit_root, text, fragment, offset } = *written;
    let in_rapid_game = || {
        !root.is_empty() && (consumes_framework(root, kit_root) || Path::new(&jspath::join(Style::native(), &[root, "rust", "assets", "rg-meshkit-script"])).exists())
    };
    if !file.to_ascii_lowercase().ends_with(".rhai") || !in_rapid_game() {
        return String::new();
    }
    let span = fragment.split('\n').count();
    let wrote = |n: usize| offset.is_none_or(|at| n > at && n <= at + span && !skip(n - at));
    let hits: Vec<Choice> = choices(text).into_iter().filter(|h| wrote(h.line) || wrote(h.from)).collect();
    if hits.is_empty() {
        return String::new();
    }
    let listed: Vec<String> = hits.iter().take(MAX_SHOWN).map(|h| format!("  {}: {}", h.line, h.text)).collect();
    let more = if hits.len() > MAX_SHOWN { format!("\n  and {} more line(s)", hits.len() - MAX_SHOWN) } else { String::new() };
    format!(
        "WARN seed-choice ({file}): a choice rolled from the seed. On a RapidGame project an asset varies only through its declared dials (KIT-D210).\n{}{more}\n  Declare each choice as a dial (params) and read it from `p`; no dial value means \"seeded\". Keep the seed for fine scatter only (straw, scuffs, grain).",
        listed.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The patterns are built at first use and a build that fails leaves its lock poisoned for the resident service, so
    /// each is used here.
    #[test]
    fn every_pattern_builds_and_a_zero_meaning_seeded_is_found() {
        let source = "let r = rng(p.seed);\nlet n = r.below(3);\n#{ label: \"0 = seeded\" }\n#{ label: \"Wood color\" }\n#{ label: \"0 = seeds2\" }\n";
        let found: Vec<(bool, usize)> = choices(source).iter().map(|c| (c.roll, c.line)).collect();
        assert_eq!(found, [(true, 2), (false, 3)]);
        assert!(ZERO_IS_SEED.is_match("0 by the seed.").expect("matched"));
        assert!(!ZERO_IS_SEED.is_match("10 = seeded").expect("matched"));
    }
}
