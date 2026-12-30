//! Why cargo compiled a crate again. A run asks cargo for its fingerprint lines; when it has ended they leave the output,
//! and the reasons they give go into the record.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

pub const LOG_ENV: &str = "CARGO_LOG";
pub const LOG_VALUE: &str = "cargo::core::compiler::fingerprint=info";
const MARKER: &str = "cargo::core::compiler::fingerprint";
const MOST_REASONS: usize = 500;
/// The folders of a changed file's path that are kept, its name counted.
const PATH_TAIL: usize = 3;

macro_rules! pattern {
    ($source:literal) => {{
        static PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new($source).expect("fixed pattern"));
        &*PATTERN
    }};
}

fn first(pattern: &Regex, text: &str) -> Option<String> {
    pattern.captures(text).map(|found| found[1].to_string())
}

fn reason_of(body: &str) -> String {
    if let Some(file) = first(pattern!(r#"ChangedFile \{.*?stale: "((?:[^"\\]|\\.)*)""#), body) {
        let slashed = file.replace("\\\\", "/").replace('\\', "/");
        let parts: Vec<&str> = slashed.split('/').filter(|part| !part.is_empty()).collect();
        return format!("source changed: {}", parts[parts.len().saturating_sub(PATH_TAIL)..].join("/"));
    }
    for (variant, reason) in [("StaleDepFingerprint", "dependency rebuilt"), ("MissingFile", "missing file"), ("RustflagsChanged", "rustflags changed")] {
        if body.contains(variant) {
            return reason.to_string();
        }
    }
    if let Some(name) = first(pattern!(r#"EnvVarChanged \{ name: "([^"]+)""#), body) {
        return format!("env changed: {name}");
    }
    format!("variant: {}", first(pattern!(r"^(\w+)"), body).unwrap_or_else(|| "unknown".to_string()))
}

#[derive(Default)]
struct Reasons(Vec<(String, String, u32)>);

impl Reasons {
    fn note(&mut self, name: &str, reason: String) {
        if let Some((_, _, count)) = self.0.iter_mut().find(|(known, why, _)| known == name && *why == reason) {
            *count += 1;
        } else if self.0.len() < MOST_REASONS {
            self.0.push((name.to_string(), reason, 1));
        }
    }
}

/// The output without its fingerprint lines, and the reasons they gave.
fn read(log: &str) -> (Vec<Value>, String) {
    let (mut kept, mut reasons) = (Vec::new(), Reasons::default());
    let (mut name, mut in_error) = (None::<String>, false);
    for line in log.split('\n') {
        if !line.contains(MARKER) {
            let goes_on = pattern!(r"^(?:\s*$|Caused by:|\s{4,}\S)").is_match(line);
            let is_status = pattern!(r"^\s+(?:Compiling|Checking|Finished|Fresh|Running|Building|Blocking|Downloaded|Updating|Documenting|Doc-tested)\b").is_match(line);
            in_error = in_error && goes_on && !is_status;
            if !in_error {
                kept.push(line);
            }
            continue;
        }
        in_error = false;
        name = first(pattern!(r"package_id=(\S+) v"), line).or_else(|| first(pattern!(r"fingerprint (?:dirty|error) for (\S+) v"), line)).or(name);
        let dirty = first(pattern!(r"\bdirty: (.+)$"), line);
        match (&name, dirty) {
            (Some(name), Some(body)) => reasons.note(name, reason_of(&body)),
            (Some(name), None) if pattern!(r"\berr: failed to read\b").is_match(line) => {
                reasons.note(name, "cold: no earlier fingerprint".to_string());
                in_error = true;
            }
            _ => in_error = line.contains("fingerprint error for"),
        }
    }
    (reasons.0.into_iter().map(|(name, reason, count)| json!({ "crate": name, "reason": reason, "count": count })).collect(), kept.join("\n"))
}

/// Takes the fingerprint lines out of the output file; the reasons, `None` when it held no such line.
pub fn harvest(file: &str) -> Option<Vec<Value>> {
    let bytes = std::fs::read(file).ok()?;
    let log = String::from_utf8_lossy(&bytes);
    if !log.contains(MARKER) {
        return None;
    }
    let (reasons, text) = read(&log);
    // The reasons stand without it; the output then keeps cargo's own lines.
    let _ = std::fs::write(file, text);
    Some(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reasons_leave_the_output_and_are_counted() {
        let log = format!(
            "   Compiling a v1\nINFO {MARKER}: fingerprint dirty for serde v1.0.0 (x)\nINFO {MARKER}: dirty: ChangedFile {{ reference: \"r\", stale: \"D:\\\\\\\\g\\\\\\\\crates\\\\\\\\a\\\\\\\\src\\\\\\\\lib.rs\" }}\nINFO {MARKER}: dirty: MissingFile {{ path: \"x\" }}\nINFO {MARKER}: dirty: MissingFile {{ path: \"y\" }}\nINFO {MARKER}: fingerprint error for b v2 (y)\nINFO {MARKER}:     err: failed to read `z`\n\nCaused by:\n    no such file\n    Finished in 1 s\ndone"
        );
        let (reasons, text) = read(&log);
        assert_eq!(text, "   Compiling a v1\n    Finished in 1 s\ndone");
        assert_eq!(
            reasons,
            [
                json!({ "crate": "serde", "reason": "source changed: a/src/lib.rs", "count": 1 }),
                json!({ "crate": "serde", "reason": "missing file", "count": 2 }),
                json!({ "crate": "b", "reason": "cold: no earlier fingerprint", "count": 1 }),
            ]
        );
    }
}
