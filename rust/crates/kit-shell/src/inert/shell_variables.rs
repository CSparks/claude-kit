//! The plain literal a variable holds when the command itself assigns it: one literal assignment that runs
//! unconditionally before the use, the only write to that name in the command, in a command whose every segment is known
//! to leave variables alone. Anything the allowlist does not recognise leaves every variable unresolved.

mod expand;
mod safety;

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::js::{self, SPACE_CLASS};
use crate::shell_segments::{dequoted, shell_tokens, Segments};

pub use expand::expand_variables;
use safety::leaves_variables_alone;

/// The variables one segment can read. Keys of a PowerShell map are lower-case.
pub type Values = HashMap<String, String>;

pub(crate) fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static BASH_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)^([A-Za-z_][A-Za-z0-9_]*)=(.*)$"));
static BASH_DECLARE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:export|declare|typeset|readonly|local)$"));
static PS_ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"^[{SPACE_CLASS}]*\$([A-Za-z_][A-Za-z0-9_]*)[{SPACE_CLASS}]*=[{SPACE_CLASS}]*("[^"$`]*"|'[^']*')[{SPACE_CLASS}]*$"#
    ))
});
static IMPURE_VALUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^~|[$`\n]"));
static BASH_ESCAPE_IN_DOUBLE_QUOTES: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\\[\\"$`]|\\$"#));
static SHELL_OWNED_NAMES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:pwd|oldpwd|random|srandom|seconds|lineno|bashpid|reply|optind|optarg|shlvl|_)$|^(?:epoch|bash_|comp_)")
});

const CHAIN: &str = "&&";

fn is_powershell(shell: &str) -> bool {
    shell == "powershell"
}

fn shell_owned(name: &str) -> bool {
    SHELL_OWNED_NAMES.is_match(&name.to_ascii_lowercase())
}

fn bash_value(raw: &str) -> Option<String> {
    let value = dequoted(raw);
    let refused = if raw.starts_with('\'') {
        false
    } else if raw.starts_with('"') {
        BASH_ESCAPE_IN_DOUBLE_QUOTES.is_match(&value)
    } else {
        value.contains('\\')
    };
    (!refused).then_some(value)
}

/// The assignments of a segment made of nothing but literal assignments, a leading declaration word aside.
pub fn bash_assignments(text: &str) -> Option<Vec<(String, String)>> {
    let tokens = shell_tokens(text);
    let skip = usize::from(tokens.first().is_some_and(|t| BASH_DECLARE.is_match(t)));
    let mut found = Vec::new();
    for token in &tokens[skip..] {
        let m = BASH_ASSIGN.captures(token)?;
        let value = bash_value(m.get(2).map_or("", |g| g.as_str()))?;
        found.push((m.get(1).map_or("", |g| g.as_str()).to_string(), value));
    }
    (!found.is_empty()).then_some(found)
}

fn powershell_assignments(text: &str) -> Option<Vec<(String, String)>> {
    let m = PS_ASSIGN.captures(text)?;
    let quoted = m.get(2)?.as_str();
    Some(vec![(m.get(1)?.as_str().to_string(), quoted[1..quoted.len() - 1].to_string())])
}

fn assignments_of(text: &str, shell: &str) -> Option<Vec<(String, String)>> {
    if is_powershell(shell) { powershell_assignments(text) } else { bash_assignments(text) }
}

/// How often the command writes to `name`: a bash assignment or declaration, a PowerShell assignment.
pub fn writes_to(text: &str, name: &str, shell: &str) -> usize {
    let power = is_powershell(shell);
    let (text, needle) = if power {
        (text.to_ascii_lowercase(), format!("${}", name.to_ascii_lowercase()))
    } else {
        (text.to_string(), name.to_string())
    };
    let (bytes, needle) = (text.as_bytes(), needle.as_bytes());
    // The end of the write that starts at `i`, when one does.
    let write_end = |i: usize| -> Option<usize> {
        if !bytes[i..].starts_with(needle) {
            return None;
        }
        let mut at = i + needle.len();
        if power {
            let rest = &text[at..];
            at += rest.len() - rest.trim_start_matches(js::is_space).len();
            if bytes.get(at).is_some_and(|b| b"-+*/%".contains(b)) {
                at += 1;
            }
        } else {
            let before = i.checked_sub(1).map(|p| bytes[p]);
            if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$') {
                return None;
            }
            if bytes.get(at) == Some(&b'+') {
                at += 1;
            }
        }
        (bytes.get(at) == Some(&b'=')).then_some(at + 1)
    };
    let (mut i, mut count) = (0, 0);
    while i < bytes.len() {
        match write_end(i) {
            Some(end) => {
                count += 1;
                i = end;
            }
            None => i += 1,
        }
    }
    count
}

fn key_of(name: &str, shell: &str) -> String {
    if is_powershell(shell) { name.to_lowercase() } else { name.to_string() }
}

/// Records each provable assignment: a plain literal, not a name the shell rewrites, the only write to that name in the
/// whole command.
fn remember(known: &mut Values, found: Option<Vec<(String, String)>>, whole: &str, shell: &str) {
    for (name, value) in found.unwrap_or_default() {
        if IMPURE_VALUE.is_match(&value) || shell_owned(&name) || writes_to(whole, &name, shell) != 1 {
            continue;
        }
        known.insert(key_of(&name, shell), value);
    }
}

fn trusted(parts: &Segments, shell: &str) -> bool {
    !parts.ambiguous() && parts.parts.iter().all(|s| leaves_variables_alone(&s.text, shell))
}

/// The variables each segment of `parts` can read, by segment index.
pub fn assigned_values(parts: &Segments, shell: &str) -> Vec<Values> {
    in_sequence(parts, shell, trusted(parts, shell))
}

/// Like [`assigned_values`], for judging what a segment reads, never what it may write: a value counts for a segment
/// when it and every segment before it leave variables alone, whatever runs after it.
pub fn values_at_use(parts: &Segments, shell: &str) -> Vec<Values> {
    let mut safe = !parts.ambiguous();
    in_sequence(parts, shell, safe)
        .into_iter()
        .zip(&parts.parts)
        .map(|(values, seg)| {
            safe &= leaves_variables_alone(&seg.text, shell);
            if safe { values } else { Values::new() }
        })
        .collect()
}

/// The assignments that run before each segment, none of them recorded unless `trusted`.
fn in_sequence(parts: &Segments, shell: &str, trusted: bool) -> Vec<Values> {
    let mut reads = Vec::new();
    let mut known = Values::new();
    let mut chained = Values::new();
    for (i, seg) in parts.parts.iter().enumerate() {
        if seg.after != CHAIN {
            chained.clear();
        }
        let mut visible = known.clone();
        visible.extend(chained.clone());
        reads.push(visible);
        let sequential = trusted && parts.parts.get(i + 1).is_some_and(|n| n.after == ";" || n.after == CHAIN);
        let into = match seg.after {
            "start" | ";" => Some(&mut known),
            CHAIN => Some(&mut chained),
            _ => None,
        };
        if let Some(into) = into.filter(|_| sequential) {
            remember(into, assignments_of(&seg.text, shell), &parts.text, shell);
        }
    }
    reads
}

/// Like [`assigned_values`], for judging what a command names, never what it may write: every provable bare assignment in
/// an earlier segment counts, whatever surrounds it.
pub fn preceding_values(parts: &Segments, shell: &str) -> Vec<Values> {
    let mut known = Values::new();
    let mut reads = Vec::new();
    for seg in &parts.parts {
        reads.push(known.clone());
        remember(&mut known, assignments_of(&seg.text, shell), &parts.text, shell);
    }
    reads
}

