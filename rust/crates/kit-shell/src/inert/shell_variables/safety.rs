//! Whether a segment is known to leave shell variables alone.

use std::sync::LazyLock;

use regex::Regex;

use super::{assignments_of, is_powershell, pattern, BASH_ASSIGN};
use crate::js::{self, SPACE_CLASS};
use crate::shell_segments::{dequoted, shell_tokens};

/// Commands that read, write or delete files, or run as a child process, and never bind a shell variable.
const SAFE_COMMANDS: &[&str] = &[
    "cp", "copy", "copy-item", "mv", "move-item", "rm", "rmdir", "remove-item", "install", "touch", "mkdir", "md",
    "echo", "cd", "set-location", "ls", "dir", "get-childitem", "pwd", "true", "[", "test", "bash", "sh", "node",
    "cargo", "git", "rg", "grep", "head", "tail", "cat", "wc",
];
const EVALUATING_TEST_FLAG: &str = "-v";
const DASH: &str = r"\-–—―";
const POWERSHELL_VARIABLE_PARAMETERS: [&str; 5] =
    ["errorvariable", "warningvariable", "informationvariable", "outvariable", "pipelinevariable"];
const POWERSHELL_VARIABLE_ALIASES: [&str; 5] = ["ev", "wv", "iv", "ov", "pv"];
/// Names that change how a later word expands or which program a command word runs.
const COMMAND_CONTROL_NAMES: [&str; 2] = ["IFS", "PATH"];

static WHOLE_SUBSHELL: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^[{SPACE_CLASS}]*\(([^()]*)\)[{SPACE_CLASS}]*$")));
static LITERAL_TEST_OPERAND: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^(?:\]|!|[A-Za-z0-9_@%+=!:,./~-]+|'[^']*'|"[^"$`\\]*")$"#));
static BASH_EVALUATING: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`|[<>]\(|\$\[|\$\{[^}]*="));
static POWERSHELL_EVALUATING: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"[({{`]|[{SPACE_CLASS}]@")));
static POWERSHELL_PARAMETER: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[{DASH}]([A-Za-z]+)")));
static POWERSHELL_PARAMETER_BINDING: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[{DASH}][A-Za-z]+:")));
static DRIVE_LETTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z]:"));
static SCOPE_QUALIFIER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$[A-Za-z0-9_]+:"));

/// A PowerShell common parameter that stores a stream in a variable: the alias, the full name or any prefix of it.
fn binds_variable(token: &str) -> bool {
    let token = dequoted(token);
    let name = POWERSHELL_PARAMETER
        .captures(&token)
        .and_then(|m| m.get(1))
        .map_or_else(String::new, |m| m.as_str().to_ascii_lowercase());
    POWERSHELL_VARIABLE_ALIASES.contains(&name.as_str())
        || (name.len() > 1 && POWERSHELL_VARIABLE_PARAMETERS.iter().any(|p| p.starts_with(&name)))
}

/// A PowerShell token that names a provider path: a colon that is no parameter binding, drive or `$scope:` qualifier.
fn names_provider_path(token: &str) -> bool {
    let token = dequoted(token);
    let rest = POWERSHELL_PARAMETER_BINDING.replace(&token, "");
    let rest = DRIVE_LETTER.replace(&rest, "");
    SCOPE_QUALIFIER.replace_all(&rest, "").contains(':')
}

fn controls_commands<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|name| COMMAND_CONTROL_NAMES.contains(&name))
}

/// True when the segment is blank, a literal assignment, or a safe command whose text evaluates nothing.
pub(super) fn leaves_variables_alone(text: &str, shell: &str) -> bool {
    if js::trim(text).is_empty() {
        return true;
    }
    let power = is_powershell(shell);
    if (if power { &POWERSHELL_EVALUATING } else { &BASH_EVALUATING }).is_match(text) {
        return false;
    }
    if let Some(assigned) = assignments_of(text, shell) {
        return !controls_commands(assigned.iter().map(|(name, _)| name.as_str()));
    }
    let inner = if power { None } else { WHOLE_SUBSHELL.captures(text).and_then(|m| m.get(1)) };
    let tokens = shell_tokens(inner.map_or(text, |m| m.as_str()));
    let at = if power { Some(0) } else { tokens.iter().position(|t| !BASH_ASSIGN.is_match(t)) };
    // A PowerShell segment with no token makes the JavaScript throw; here it proves nothing.
    let Some(at) = at.filter(|&at| at < tokens.len()) else { return false };
    let command = dequoted(&tokens[at]);
    let looked_up = if power { command.to_lowercase() } else { command.clone() };
    if !SAFE_COMMANDS.contains(&looked_up.as_str()) {
        return false;
    }
    if power {
        return !tokens.iter().any(|t| binds_variable(t) || names_provider_path(t));
    }
    let literal = |t: &String| LITERAL_TEST_OPERAND.is_match(t) && dequoted(t) != EVALUATING_TEST_FLAG;
    if (command == "[" || command == "test") && !tokens[at + 1..].iter().all(literal) {
        return false;
    }
    !controls_commands(tokens[..at].iter().filter_map(|t| BASH_ASSIGN.captures(t)?.get(1).map(|m| m.as_str())))
}
