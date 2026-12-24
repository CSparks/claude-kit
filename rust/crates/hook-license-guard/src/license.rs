//! What a registry's answer says about a license: permissive, or why the dependency is refused.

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

/// The standard output of `npm view <pkg> license --json`. A list, one license per matching version, passes only when
/// each of them does.
pub(crate) fn of_npm(output: &str) -> Option<Finding> {
    let raw = jstext::trim(output);
    let (license, passes) = match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => {
            let passes = !items.is_empty() && items.iter().all(|item| permissive(&if_truthy(item)));
            (as_text(&Value::Array(items)), passes)
        }
        Ok(value) => {
            let license = if_truthy(&value);
            let passes = permissive(&license);
            (license, passes)
        }
        Err(_) => {
            let bare = raw.strip_prefix('"').unwrap_or(raw);
            let license = bare.strip_suffix('"').unwrap_or(bare).to_string();
            let passes = permissive(&license);
            (license, passes)
        }
    };
    (!passes).then(|| finding(jstext::trim(&license)))
}

/// The crates.io record of a crate, judged by the version entry asked for. `None` when the record names no license for
/// it, so nothing could be told.
pub(crate) fn of_crate(body: &str, asked: &str) -> Option<Option<Finding>> {
    let record: Value = serde_json::from_str(body).ok()?;
    let license = jstext::trim(version_entry(&record, asked)?.get("license")?.as_str()?);
    if license.is_empty() {
        return None;
    }
    Some((!permissive(license)).then(|| finding(license)))
}

/// The entry of `asked`, the newest stable version when none is asked. A partial version is the newest under it.
fn version_entry<'a>(record: &'a Value, asked: &str) -> Option<&'a Value> {
    let versions = record.get("versions")?.as_array()?;
    let asked = asked.trim_start_matches(['^', '~', '=', 'v']);
    let numbered = |num: &str| versions.iter().find(|entry| entry.get("num").and_then(Value::as_str) == Some(num));
    let live = |entry: &&Value| entry.get("yanked").and_then(Value::as_bool) != Some(true);
    if asked.is_empty() || asked == "*" {
        let named = |key: &str| record.get("crate")?.get(key)?.as_str();
        let newest = named("max_stable_version").or_else(|| named("max_version"));
        return newest.and_then(numbered).or_else(|| versions.iter().find(live));
    }
    let under = format!("{asked}.");
    numbered(asked).or_else(|| {
        versions.iter().filter(live).find(|entry| {
            entry.get("num").and_then(Value::as_str).is_some_and(|num| num.starts_with(&under))
        })
    })
}

/// True when a license expression lets the dependency in: each part joined by `AND`, one part of those joined by `OR`.
/// `AND` binds tighter, `WITH` adds an exception to its license, and `/` is the old spelling of `OR`.
fn permissive(license: &str) -> bool {
    let mut lower = jstext::trim(license).to_ascii_lowercase();
    if !lower.starts_with("see license") {
        lower = lower.replace('/', " or ");
    }
    let spaced = lower.replace('(', " ( ").replace(')', " ) ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    any_of(&words, &mut at) == Some(true) && at == words.len()
}

/// The `OR` level; `None` for text that is no expression.
fn any_of(words: &[&str], at: &mut usize) -> Option<bool> {
    let mut passes = all_of(words, at)?;
    while words.get(*at) == Some(&"or") {
        *at += 1;
        passes |= all_of(words, at)?;
    }
    Some(passes)
}

fn all_of(words: &[&str], at: &mut usize) -> Option<bool> {
    let mut passes = term(words, at)?;
    while words.get(*at) == Some(&"and") {
        *at += 1;
        passes &= term(words, at)?;
    }
    Some(passes)
}

/// A bracketed expression, or one license: the words up to the next operator, such as `apache license 2.0`.
fn term(words: &[&str], at: &mut usize) -> Option<bool> {
    if words.get(*at) == Some(&"(") {
        *at += 1;
        let passes = any_of(words, at)?;
        (words.get(*at) == Some(&")")).then(|| *at += 1)?;
        return Some(passes);
    }
    let start = *at;
    while words.get(*at).is_some_and(|word| !["and", "or", "(", ")"].contains(word)) {
        *at += 1;
    }
    let name = words.get(start..*at)?.join(" ");
    // A permissive id ends where its letters do: `unlicensed` is not `unlicense`.
    let known = |id: &&str| name.strip_prefix(*id).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    (!name.is_empty()).then(|| PERMISSIVE.iter().any(known))
}

fn finding(license: &str) -> Finding {
    let lower = license.to_ascii_lowercase();
    let reason = if COPYLEFT.iter().any(|id| lower.contains(id)) {
        "copyleft license"
    } else if UNDECLARED.contains(&lower.as_str()) {
        "no license declared (unlicensed)"
    } else {
        "unrecognised license — verify it is permissive before adding"
    };
    Finding { license: license.to_string(), reason }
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
