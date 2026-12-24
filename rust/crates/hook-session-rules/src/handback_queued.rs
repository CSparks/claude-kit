//! A successor the dispatch guard queued behind an in-flight worker changes the step the reconciler names for its
//! ticket (hooks/lib/handback-queued.mjs): `queued` while the blocker runs, `dispatch-queued` once it ended.

use kit_base::jstext;
use kit_store::dispatch::Row;
use kit_store::questions::queued_dispatch::read_queued;
use serde_json::Value;

use crate::handback::Item;

pub const QUEUED: &str = "queued";
pub const DISPATCH_QUEUED: &str = "dispatch-queued";

const DISPATCHABLE_STEPS: [&str; 2] = ["successor", "fresh-worker"];
const ENDED: [&str; 6] = ["done", "error", "killed", "stale", "collected", "merged"];
const BRIEF_SHOWN: usize = 400;

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn shown(row: &Value, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(other) => jstext::to_json(other),
        None => "undefined".to_string(),
    }
}

/// The newest row for the ticket queued after the item's agent retired.
fn live_row<'a>(queued: &'a [Value], ticket: &str, retired: &str) -> Option<&'a Value> {
    let mut newest: Option<&Value> = None;
    for row in queued {
        let cites = row.get("tickets").and_then(Value::as_array).is_some_and(|t| t.iter().any(|v| v == ticket));
        if cites && !jstext::cmp_utf16(text(row, "ts"), retired).is_lt() && newest.is_none_or(|held| jstext::cmp_utf16(text(row, "ts"), text(held, "ts")).is_gt()) {
            newest = Some(row);
        }
    }
    newest
}

pub fn apply_queued(root: &str, rows: &[Row], items: Vec<Item>) -> Vec<Item> {
    let queued = read_queued(root);
    if queued.is_empty() {
        return items;
    }
    items
        .into_iter()
        .map(|item| {
            let Some(ticket) = item.ticket.clone().filter(|t| !t.is_empty() && DISPATCHABLE_STEPS.contains(&item.step)) else { return item };
            let Some(held) = live_row(&queued, &ticket, &item.retired) else { return item };
            let (blocked_by, id) = (shown(held, "blockedBy"), shown(held, "id"));
            let blocker = held.get("blockedBy").and_then(|by| rows.iter().find(|r| r.get("id") == Some(by)));
            let running = blocker.is_some_and(|r| !r.get("status").and_then(Value::as_str).is_some_and(|s| ENDED.contains(&s)));
            if running {
                return Item { step: QUEUED, text: format!("QUEUED: {ticket} waits behind in-flight worker {blocked_by} (brief held as {id})"), ..item };
            }
            let brief: Vec<u16> = shown(held, "brief").encode_utf16().take(BRIEF_SHOWN).collect();
            let text = format!(
                "HELD BRIEF: {ticket} was queued behind {blocked_by}, which has ended. Held brief ({id}): {}. It may be stale or superseded: the maintainer decides whether it runs",
                String::from_utf16_lossy(&brief)
            );
            Item { step: DISPATCH_QUEUED, text, ..item }
        })
        .collect()
}
