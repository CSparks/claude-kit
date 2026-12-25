//! The command a bare `$NAME` leads a segment with, when the command itself assigns NAME once. Judged for what the
//! command NAMES, never for what it may write: an assignment counts when it is the only write to the name, a bare bash
//! `NAME=value` segment that `;`, `&&` or the start of the command joins to the segment after it, with no substitution
//! in the value. PowerShell is not read.

use std::sync::LazyLock;

use regex::Regex;

use super::{ascii_any_case, pattern};
use crate::command_lead::from_command_word;
use crate::inert::shell_variables::{bash_assignments, writes_to, Values};
use crate::js::SPACE_CLASS;
use crate::shell_segments::Segments;

const BASH: &str = "bash";

static SUBSTITUTING_VALUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"[`\n]|\$\(|\$\{[^}]*=|[<>]\(|\$\["));
static REBOUND_NAMES: LazyLock<Regex> = LazyLock::new(|| {
    let names = ascii_any_case("IFS|PATH|pwd|oldpwd|random|srandom|seconds|lineno|bashpid|reply|optind|optarg|shlvl|_");
    pattern(&format!("^(?:{names})$"))
});
static LEADING_VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"^\$(?:\{{([A-Za-z0-9_]+)\}}|([A-Za-z0-9_]+))(?:$|[{SPACE_CLASS}])"))
});

/// The leader values each segment of `parts` can name, by segment index; empty when the line is not read as bash.
pub fn leader_values(parts: &Segments, shell: &str) -> Vec<Values> {
    let mut reads = Vec::new();
    if shell != BASH || parts.ambiguous() {
        return reads;
    }
    let mut known = Values::new();
    for (i, segment) in parts.parts.iter().enumerate() {
        reads.push(known.clone());
        let joined = |next: &&crate::shell_segments::Segment| next.after == ";" || next.after == "&&";
        if !["start", ";", "&&"].contains(&segment.after) || parts.parts.get(i + 1).filter(joined).is_none() {
            continue;
        }
        for (name, value) in bash_assignments(&segment.text).unwrap_or_default() {
            if !SUBSTITUTING_VALUE.is_match(&value)
                && !REBOUND_NAMES.is_match(&name)
                && writes_to(&parts.text, &name, BASH) == 1
            {
                known.insert(name, value);
            }
        }
    }
    reads
}

/// `text` with a leading bare `$NAME` / `${NAME}` replaced by its value; else `text` itself.
pub fn resolve_leader(text: &str, values: Option<&Values>) -> String {
    let Some(values) = values.filter(|v| !v.is_empty()) else { return text.to_string() };
    let lead = from_command_word(text);
    let found = LEADING_VARIABLE.captures(lead).and_then(|c| c.get(1).or_else(|| c.get(2)));
    let Some(name) = found else { return text.to_string() };
    let Some(value) = values.get(name.as_str()) else { return text.to_string() };
    // The match stops at the name or its closing brace; the space after it stays.
    let end = name.end() + usize::from(lead[name.end()..].starts_with('}') && lead[..name.start()].ends_with('{'));
    format!("{value}{}", &lead[end..])
}
