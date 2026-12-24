//! The one reading of a PowerShell named parameter (`-Path`, `-LiteralPath:x`, `-Confirm:$false`), shared by the delete
//! and copy scans so a parameter is never read with the POSIX short-option rules.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;

const PATH_PARAMETERS: [&str; 4] = ["path", "literalpath", "lp", "pspath"];

static PARAMETER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-([A-Za-z][A-Za-z0-9_-]*)(?::([^\n\r\u{2028}\u{2029}]*))?$"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// Lower case.
    pub name: String,
    /// The text after a colon.
    pub value: Option<String>,
}

/// The parameter a word is, or `None`.
pub fn parameter_of(word: &str) -> Option<Parameter> {
    let found = PARAMETER.captures(word)?;
    Some(Parameter { name: found[1].to_ascii_lowercase(), value: found.get(2).map(|m| m.as_str().to_string()) })
}

/// True for -Path, -LiteralPath and their aliases: the parameter's value is a path.
pub fn is_path_parameter(name: &str) -> bool {
    PATH_PARAMETERS.contains(&name)
}
