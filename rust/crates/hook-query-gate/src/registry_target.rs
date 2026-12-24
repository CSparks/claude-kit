//! Which dependency-source tree a search targets, the cargo registry or a repo's vendor folder
//! (hooks/lib/registry-target.mjs).

use std::sync::LazyLock;

use regex::Regex;

use crate::text::{pattern, slashed, unquote};

static REGISTRY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)registry/src(?:/[^/]+(?:/([^/]+))?(/{DOT}*)?)?$"));
static VENDOR: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)vendor(?:/([^/]+))?(/{DOT}*)?$"));
static FILE_TAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[A-Za-z0-9]{1,6}$"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|'[^']*'|[^{S}]+"#));
static SPEC_QUOTE_FREE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_.-]+$"));

/// A crate folder name; `+` carries the build part of a version. Anything else is not printed into a command.
static CRATE_SPEC: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_.+-]+$"));

const PLACEHOLDER: &str = "<crate-version>";

/// A dependency tree a search names; `spec` is None when the crate is not named.
#[derive(Debug, PartialEq, Eq)]
pub struct Dependency {
    pub spec: Option<String>,
}

fn dependency_target(command: &str, want_file: bool) -> Option<Dependency> {
    TOKEN
        .find_iter(command)
        .map(|t| slashed(unquote(t.as_str())))
        .filter(|t| !t.starts_with('-') && t.contains('/') && !t.contains("node_modules/"))
        .find_map(|t| {
            let found = REGISTRY.captures(&t).or_else(|| VENDOR.captures(&t))?;
            let is_file = found.get(2).is_some_and(|tail| FILE_TAIL.is_match(tail.as_str()));
            (is_file == want_file).then(|| Dependency {
                spec: found.get(1).map(|c| c.as_str()).filter(|c| CRATE_SPEC.is_match(c)).map(str::to_string),
            })
        })
}

/// A crate or a folder of a dependency tree.
pub fn registry_target(command: &str) -> Option<Dependency> {
    dependency_target(command, false)
}

/// A named file inside a crate: the crate that holds it.
pub fn registry_file_target(command: &str) -> Option<Dependency> {
    dependency_target(command, true)
}

/// The exact `q code … --registry …` command.
pub fn registry_line(spec: Option<&str>, searched: Option<&str>, q: &str) -> String {
    let text = match searched.filter(|s| !s.is_empty()) {
        Some(s) if SPEC_QUOTE_FREE.is_match(s) => s.to_string(),
        Some(s) => format!("'{}'", s.replace('\'', r"'\''")),
        None => "<text>".to_string(),
    };
    format!("node \"{q}\" code {text} --registry {}", spec.filter(|s| !s.is_empty()).unwrap_or(PLACEHOLDER))
}
