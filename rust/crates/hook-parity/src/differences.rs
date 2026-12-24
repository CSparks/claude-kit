//! The deliberate differences between the JavaScript and the Rust, read from `differences.json`.

use serde_json::Value;

use crate::side::kit_root;
use crate::Outcome;

/// What one way is expected to answer: its exit status, and a text its output holds ("" when it prints nothing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub status: Option<i64>,
    pub says: String,
}

#[derive(Clone, Debug)]
pub struct Difference {
    /// The hook's name without `.mjs`, or `lib:<function>` for a difference below every hook.
    pub check: String,
    /// The part of a payload that brings the difference out.
    pub input: Value,
    pub javascript: Expected,
    pub rust: Expected,
    pub ticket: String,
}

impl Expected {
    fn read(value: &Value) -> Option<Expected> {
        Some(Expected { status: value.get("status").and_then(Value::as_i64), says: value.get("says")?.as_str()?.to_string() })
    }

    fn holds(&self, outcome: &Outcome) -> bool {
        let said = format!("{}{}", outcome.stdout, outcome.stderr);
        self.status.is_none_or(|status| status == i64::from(outcome.status))
            && if self.says.is_empty() { said.is_empty() } else { said.contains(&self.says) }
    }
}

/// True when every field of `part` is in `whole` with the same value.
fn holds_part(whole: &Value, part: &Value) -> bool {
    match part.as_object() {
        Some(fields) => fields.iter().all(|(name, value)| whole.get(name).is_some_and(|found| holds_part(found, value))),
        None => whole == part,
    }
}

/// The listed differences. Panics on a list that cannot be read, so a broken entry never passes a case.
pub fn listed() -> Vec<Difference> {
    let file = format!("{}/rust/crates/hook-parity/differences.json", kit_root());
    let text = std::fs::read_to_string(&file).expect("differences.json");
    let entries: Vec<Value> = serde_json::from_str(&text).expect("differences.json is a JSON list");
    entries
        .iter()
        .map(|entry| {
            let text = |field: &str| entry.get(field)?.as_str().map(str::to_string);
            let read = || {
                Some(Difference {
                    check: text("check")?,
                    input: entry.get("input")?.clone(),
                    javascript: Expected::read(entry.get("javascript")?)?,
                    rust: Expected::read(entry.get("rust")?)?,
                    ticket: text("ticket")?,
                })
            };
            read().unwrap_or_else(|| panic!("differences.json: an entry lacks a field: {entry}"))
        })
        .collect()
}

/// A case passes when the two ways agree and nothing is listed for it, or when they differ the way its entry says.
pub fn judge(
    list: &[Difference],
    check: &str,
    payload: &Value,
    found: Option<&str>,
    javascript: &Outcome,
    rust: &Outcome,
) -> Result<(), String> {
    let entries: Vec<&Difference> = list.iter().filter(|d| d.check == check && holds_part(payload, &d.input)).collect();
    match (entries.as_slice(), found) {
        ([], None) => Ok(()),
        ([], Some(found)) => Err(format!("{check} differs: {found}")),
        ([entry], None) => Err(format!("{check}: the difference listed under {} no longer differs; remove its entry", entry.ticket)),
        ([entry], Some(found)) if !(entry.javascript.holds(javascript) && entry.rust.holds(rust)) => {
            Err(format!("{check} differs, not as {} lists it: {found}", entry.ticket))
        }
        ([_], Some(_)) => Ok(()),
        (several, _) => Err(format!("{check}: {} entries cover one case; each case has one", several.len())),
    }
}
