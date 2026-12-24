//! What a registry's answer says about a license: nothing, or why the dependency is refused.

use kit_base::jstext;
use serde_json::Value;

const COPYLEFT: [&str; 10] = ["gpl", "agpl", "lgpl", "eupl", "cddl", "osl", "mpl", "sspl", "copyleft", "cecill"];
const PERMISSIVE: [&str; 11] =
    ["mit", "apache", "bsd", "isc", "artistic", "zlib", "unlicense", "cc0", "wtfpl", "0bsd", "blueoak"];
const UNDECLARED: [&str; 5] = ["unlicensed", "unlicenced", "see license", "unknown", ""];

#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub license: String,
    pub reason: &'static str,
}

/// The standard output of `npm view <pkg> license --json`.
pub(crate) fn of_npm(output: &str) -> Option<Finding> {
    let raw = jstext::trim(output);
    let license = match serde_json::from_str::<Value>(raw) {
        Ok(value) => if_truthy(&value),
        Err(_) => {
            let bare = raw.strip_prefix('"').unwrap_or(raw);
            bare.strip_suffix('"').unwrap_or(bare).to_string()
        }
    };
    refused(jstext::trim(&license))
}

/// The body of the crates.io record of a crate. A record naming no license refuses nothing.
pub(crate) fn of_crate(body: &str) -> Option<Finding> {
    let record: Value = serde_json::from_str(body).ok()?;
    let license = jstext::trim(record.get("crate")?.get("license")?.as_str()?);
    if license.is_empty() {
        return None;
    }
    refused(license)
}

fn refused(license: &str) -> Option<Finding> {
    let lower = license.to_ascii_lowercase();
    let copyleft = COPYLEFT.iter().any(|id| lower.contains(id));
    // A permissive first term does not clear a copyleft one joined to it with AND.
    let joined = copyleft && lower.split(|c: char| c.is_whitespace() || c == '(' || c == ')').any(|word| word == "and");
    // A permissive id ends where its letters do: `unlicensed` is not `unlicense`.
    let permissive = |id: &&str| lower.strip_prefix(*id).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    if !joined && PERMISSIVE.iter().any(permissive) {
        return None;
    }
    let reason = if copyleft {
        "copyleft license"
    } else if UNDECLARED.contains(&lower.as_str()) {
        "no license declared (unlicensed)"
    } else {
        "unrecognised license — verify it is permissive before adding"
    };
    Some(Finding { license: license.to_string(), reason })
}

/// `String(value || '')`.
fn if_truthy(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Number(n) if n.as_f64() == Some(0.0) => String::new(),
        other => as_text(other),
    }
}

/// `String(value)`.
fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            items.iter().map(|item| if item.is_null() { String::new() } else { as_text(item) }).collect::<Vec<_>>().join(",")
        }
        Value::Object(_) => "[object Object]".to_string(),
        other => jstext::to_json(other),
    }
}
