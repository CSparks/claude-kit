//! The wait for a lagging confirmation before a shell call is blamed for a file (hooks/lib/settle-writes.mjs). An Edit or
//! Write is known twice, by the prediction made before the tool runs and the confirmation after it, which can lag by
//! seconds. A prediction nothing confirms owns nothing.

use std::thread::sleep;
use std::time::{Duration, Instant};

use kit_base::{jstext, Env};
use kit_store::tickets::tool_write_ledger::tool_write_entries;
use kit_store::turn_state::TurnStore;
use serde_json::Value;

const WRITE_SETTLE_MS: u64 = 30_000;
pub const SETTLE_POLL_MS: u64 = 100;
const PREDICTION_LEAD_MS: i64 = 30_000;
const SETTLE_ENV: &str = "CLAUDE_KIT_WRITE_SETTLE_MS";

/// `Number(text)` when it is zero or more.
fn wait_ms(text: &str) -> Option<u64> {
    let text = jstext::trim(text);
    let radix = |prefix: &str, base: u32| {
        let digits = text.strip_prefix(prefix).or_else(|| text.strip_prefix(&prefix.to_uppercase()))?;
        u64::from_str_radix(digits, base).ok()
    };
    if text.is_empty() {
        return Some(0);
    }
    if let Some(value) = radix("0x", 16).or_else(|| radix("0o", 8)).or_else(|| radix("0b", 2)) {
        return Some(value);
    }
    let decimal = text.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) || text.trim_start_matches('+') == "Infinity";
    let value: f64 = decimal.then(|| text.parse().ok()).flatten()?;
    (value >= 0.0).then_some(value as u64)
}

pub fn settle_ms_from_env(env: &Env) -> u64 {
    env.non_empty(SETTLE_ENV).and_then(wait_ms).unwrap_or(WRITE_SETTLE_MS)
}

/// True when a writer's unconfirmed prediction of `hash` for `rel` was made shortly before `since_ms`, or since.
pub fn has_pending_prediction(turns: &TurnStore, root: &str, rel: &str, hash: &str, since_ms: i64) -> bool {
    !hash.is_empty()
        && tool_write_entries(turns, root, rel).iter().any(|e| {
            e.get("h").and_then(Value::as_str) == Some(hash)
                && e.get("c") != Some(&Value::Bool(true))
                && e.get("ts").and_then(Value::as_f64).unwrap_or(0.0) >= (since_ms - PREDICTION_LEAD_MS) as f64
        })
}

/// `rels` without every file `proven`, once no remaining file is `pending` or `max` ran out.
pub fn settle_owned(rels: &[String], pending: &dyn Fn(&str) -> bool, proven: &dyn Fn(&str) -> bool, max: Duration, poll_ms: u64) -> Vec<String> {
    let end = Instant::now() + max;
    let mut owned: Vec<String> = rels.iter().filter(|rel| !proven(rel)).cloned().collect();
    while owned.iter().any(|rel| pending(rel)) && Instant::now() < end {
        sleep(Duration::from_millis(poll_ms));
        owned.retain(|rel| !proven(rel));
    }
    owned
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_wait_is_read_as_javascript_reads_a_number() {
        for (text, expected) in [("0", 0), ("1500", 1500), (" 20 ", 20), ("1e3", 1000), ("0x10", 16), ("  ", 0)] {
            assert_eq!(wait_ms(text), Some(expected), "{text:?}");
        }
        for text in ["-1", "soon", "12ms", "inf", "nan"] {
            assert_eq!(wait_ms(text), None, "{text:?}");
        }
    }

    #[test]
    fn settling_waits_only_while_a_file_is_pending() {
        let rels = ["a".to_string(), "b".to_string()];
        let polls = Cell::new(0);
        let proven = |rel: &str| {
            polls.set(polls.get() + 1);
            rel == "a" && polls.get() > 3
        };
        let owned = settle_owned(&rels, &|rel| rel == "a", &proven, Duration::from_secs(5), 1);
        assert_eq!(owned, ["b"]);
        assert_eq!(settle_owned(&rels, &|_| false, &|_| false, Duration::from_secs(5), 1), rels);
    }
}
