//! The path a shell write names, with the variables the command assigns expanded (hooks/lib/hit-path-variables.mjs).
//! Only an assignment the command proves expands; a leading OS temp variable the command does not touch expands to the
//! temp folder, once; anything else stays as written and is judged fail-closed.

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;
use serde_json::Value;

use crate::hits::scan_types::{segment_of, Hit};
use crate::inert::shell_variables::{assigned_values, expand_variables};
use crate::shell_segments::segments;
use crate::temp_variables::expand_temp_variable;

use super::pattern;

static VARIABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{?[A-Za-z_]|%[A-Za-z_]+%|`"));

/// The path of a hit of `command`, resolved.
pub fn hit_path(found: &Hit, command: &str, shell: &str, env: &Env) -> String {
    let path = found.get("path").and_then(Value::as_str).unwrap_or("");
    if !VARIABLE.is_match(path) {
        return path.to_string();
    }
    let temp = expand_temp_variable(path, command, shell, env);
    if temp != path {
        return temp;
    }
    let values = assigned_values(&segments(command, shell), shell);
    let quoted = format!("\"{path}\"");
    let expanded = expand_variables(&quoted, segment_of(found).and_then(|at| values.get(at)), shell);
    let mut inner = expanded.chars();
    inner.next();
    inner.next_back();
    inner.as_str().to_string()
}
