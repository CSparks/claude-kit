//! Claims the files a `land-patch` call wrote for the writer that ran it (hooks/lib/landing-record.mjs, KIT-T2069).
//! The verb records them; only the hook of the call knows the agent.

use std::sync::LazyLock;

use kit_store::tool_writes::record_tool_write;
use kit_store::turn_state::TurnStore;
use regex::Regex;
use serde_json::{json, Value};

const SLOT: &str = "landpatch";
const CLAIM_WINDOW_MS: i64 = 10 * 60 * 1000;

/// The verb as a command word; what follows it is checked by [`lands`].
static LAND_VERB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[\s;&|(])land-patch(?:\.mjs)?\s").expect("a fixed pattern"));

pub fn lands(command: &str) -> bool {
    LAND_VERB.is_match(command)
}

/// The unclaimed landings younger than ten minutes whose unit the command names join `writer`'s edits.
pub fn claim_landings(turns: &TurnStore, root: &str, command: &str, writer: &str, now_ms: i64) {
    if writer.is_empty() {
        return;
    }
    let records = turns.read_records(root, SLOT);
    let claimed: Vec<&str> = records.iter().filter_map(|r| r["claim"].as_str()).collect();
    let mine = records.iter().filter(|r| {
        let id = r["id"].as_str().unwrap_or("");
        let fresh = now_ms - r["ts"].as_i64().unwrap_or(0) <= CLAIM_WINDOW_MS;
        !id.is_empty() && !claimed.contains(&id) && fresh && command.contains(r["unit"].as_str().unwrap_or("undefined"))
    });
    for record in mine {
        let ts = record["ts"].as_i64().unwrap_or(now_ms);
        for file in record["files"].as_array().into_iter().flatten() {
            let text = |key: &str| file.get(key).and_then(Value::as_str).unwrap_or("");
            record_tool_write(turns, root, text("p"), text("h"), ts, writer, false);
        }
        turns.append_record(root, SLOT, &json!({ "claim": record["id"], "w": writer, "ts": now_ms }));
    }
}
