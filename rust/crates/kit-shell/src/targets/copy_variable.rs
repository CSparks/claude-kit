//! What the source-write gate says when a cp or mv names a variable the command does not resolve: which variable, why it
//! stayed unresolved and how to write the command so it resolves.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use crate::inert::shell_variables::{why_unresolved, Unresolved, Values};
use crate::shell_segments::{dequoted, shell_tokens, Segments};

static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)[^}]*\}|([A-Za-z_][A-Za-z0-9_]*))"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyVariable {
    pub tool: String,
    pub operand: String,
    pub name: String,
    /// `None` where the JavaScript throws: the assigning segment is the last one.
    pub reason: Option<Unresolved>,
}

/// The last operand of the call that still holds a `$NAME` after the command's own literal variables expanded.
pub fn copy_variable(
    tool: &str,
    expanded_args: &str,
    parts: &Segments,
    index: usize,
    visible: Option<&Values>,
    shell: &str,
) -> Option<CopyVariable> {
    let operands = shell_tokens(expanded_args)
        .into_iter()
        .filter(|t| !t.starts_with(['-', '\u{2013}', '\u{2014}', '\u{2015}', '\'']));
    let operand = operands.map(|t| dequoted(&t)).filter(|t| REFERENCE.is_match(t)).last()?;
    let found = REFERENCE.captures(&operand)?;
    let name = found.get(1).or_else(|| found.get(2))?.as_str().to_string();
    let reason = why_unresolved(parts, index, &name, shell, visible);
    Some(CopyVariable { tool: tool.to_string(), operand, name, reason })
}

fn why(reason: Unresolved, v: &str) -> String {
    match reason {
        Unresolved::Unassigned => format!("{v} is not assigned in this command. An earlier command or the environment may hold it, but this gate sees neither."),
        Unresolved::Exported => format!("{v} is only exported by name here, so its value comes from outside this command, which this gate cannot see."),
        Unresolved::Pipe => format!("{v} is assigned in a pipeline. Each stage of a pipe runs in its own subshell, so the assignment never reaches the copy."),
        Unresolved::Chain => format!("{v} is assigned inside an && chain (behind a cd, say), and a ; or || between that chain and the copy ends it, so the copy runs outside the chain that holds the assignment."),
        Unresolved::Conditional => format!("{v} is assigned behind || or &, so the assignment may not have run when the copy does."),
        Unresolved::Later => format!("{v} is assigned after the copy that reads it."),
        Unresolved::Repeated => format!("{v} is assigned more than once in this command, so no single value is known."),
        Unresolved::Embedded => format!("{v} is assigned only inside another command (a prefix of a command, read, a for loop), which the copy does not see."),
        Unresolved::Owned => format!("{v} is a name the shell rewrites itself (PWD, RANDOM and the like), so its value is never fixed."),
        Unresolved::Impure => format!("{v} is assigned a value that is no plain literal (it holds a substitution, another variable or a tilde)."),
        Unresolved::Untrusted => format!("{v} is assigned, but another part of this command may rebind variables (an unknown command, a substitution or ambiguous quoting), so no assignment in it is trusted."),
        Unresolved::Visible => format!("{v} is assigned a value with a space or a glob character, which the shell splits or expands when it is not in double quotes."),
    }
}

const HOW_BASH: &str = "Write the path out as a literal, or assign it at the front of the command and join the copy to it with && (NAME=/literal/dir && cp <source> \"$NAME/<file>\").";
const HOW_POWERSHELL: &str = "Write the path out as a literal, or assign it as one literal before the copy ($NAME = 'C:/literal/dir'; Copy-Item <source> \"$NAME/<file>\").";
const HOW_QUOTE: &str = "Write the operand in double quotes (\"$NAME/<file>\").";

/// One block-text paragraph for a result of [`copy_variable`]; empty for none or for an unknown reason.
pub fn copy_variable_advice(found: Option<&CopyVariable>, shell: &str) -> String {
    let Some(found) = found else { return String::new() };
    let Some(reason) = found.reason else { return String::new() };
    let variable = format!("${}", found.name);
    let how = match reason {
        Unresolved::Visible => HOW_QUOTE,
        _ if shell == "powershell" => HOW_POWERSHELL,
        _ => HOW_BASH,
    };
    format!(
        "  This {} names {}: {}\n  {} A variable the gate cannot resolve leaves the copy judged as a write to the source file.\n",
        found.tool,
        found.operand,
        why(reason, &variable),
        how.replace("NAME", &found.name)
    )
}
