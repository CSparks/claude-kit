//! Who waits and in which order (scripts/broker/slot-order.mjs, build-backfill.mjs). Arrival order across the machine, with
//! three amendments: a ticket marked `priority` goes ahead of the earlier ones of its own `group`; a check goes ahead of
//! the queued tests of its folder until a test has waited `CHECK_PASSES_MS`; and a build that fits the free cores passes
//! ones that do not until one of those has waited `BYPASS_MAX_MS`.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use serde_json::{Map, Value};

use super::build_slot_store::{alive, drop_dead, look_at, names_in, still_being_written, Look};
use super::slot_write::discard;
use super::wait_reason::same_folder;
use crate::js_value;

pub const BYPASS_MAX_MS: i64 = 3 * 60_000;
pub const CHECK_PASSES_MS: i64 = 15 * 60_000;
const ARRIVAL_DIGITS: usize = 15;
pub const CHECK: &str = "check";
pub const TEST: &str = "test";

pub fn text<'a>(record: &'a Value, key: &str) -> &'a str {
    record.get(key).and_then(Value::as_str).unwrap_or("")
}

/// When the ticket was taken, `None` for a name that does not say.
pub fn arrival_ms(name: &str) -> Option<i64> {
    name.get(..ARRIVAL_DIGITS)?.parse().ok()
}

fn waited_under(name: &str, limit_ms: i64, now_ms: i64) -> bool {
    arrival_ms(name).is_some_and(|at| now_ms - at < limit_ms)
}

fn checks_first(queue: &mut [Value], now_ms: i64) {
    let checks: Vec<String> = queue.iter().filter(|t| text(t, "kind") == CHECK && !text(t, "targetDir").is_empty()).map(|t| text(t, "name").to_string()).collect();
    for name in checks {
        let Some(check) = queue.iter().find(|t| text(t, "name") == name).cloned() else { continue };
        let places: Vec<usize> = (0..queue.len()).filter(|&i| same_folder(text(&queue[i], "targetDir"), text(&check, "targetDir"))).collect();
        let mut line: Vec<Value> = places.iter().map(|&i| queue[i].clone()).collect();
        let from = line.iter().position(|t| text(t, "name") == name);
        let to = line.iter().position(|t| text(t, "kind") == TEST && waited_under(text(t, "name"), CHECK_PASSES_MS, now_ms));
        let (Some(from), Some(to)) = (from, to) else { continue };
        if to > from {
            continue;
        }
        line[to..=from].rotate_right(1);
        for (place, ticket) in places.into_iter().zip(line) {
            queue[place] = ticket;
        }
    }
}

/// The tickets in the order they take cores in.
pub fn order_tickets(mut queue: Vec<Value>, now_ms: i64) -> Vec<Value> {
    queue.sort_by(|a, b| jstext::cmp_utf16(text(a, "name"), text(b, "name")));
    let first: Vec<Value> = queue.iter().filter(|t| js_value::truthy(t.get("priority")) && !text(t, "group").is_empty()).cloned().collect();
    for ticket in first {
        let from = queue.iter().position(|t| text(t, "name") == text(&ticket, "name"));
        let to = queue.iter().position(|t| text(t, "group") == text(&ticket, "group"));
        if let (Some(from), Some(to)) = (from, to) {
            if to < from {
                queue[to..=from].rotate_right(1);
            }
        }
    }
    checks_first(&mut queue, now_ms);
    queue
}

/// The tickets of `queue` whose process is alive, `{ name, ...record }` in queue order; those of ended processes are
/// deleted. One that cannot be read yet is left alone and not listed.
pub fn live_tickets(queue: &str, now_ms: i64) -> io::Result<Vec<Value>> {
    let mut live = Vec::new();
    for name in names_in(queue)? {
        let path = jspath::join(Style::native(), &[queue, &name]);
        match look_at(&path) {
            Look::Record(Value::Object(record)) if alive(Some(&Value::Object(record.clone()))) => {
                let mut ticket = Map::from_iter([("name".to_string(), Value::from(name))]);
                ticket.extend(record);
                live.push(Value::Object(ticket));
            }
            Look::Record(_) => drop_dead(&path),
            Look::Broken if !still_being_written(&path, now_ms) => {
                discard(&path);
            }
            Look::Broken | Look::Locked | Look::Gone => {}
        }
    }
    Ok(order_tickets(live, now_ms))
}

/// Whether `name` may take cores now. `queue` is each waiting ticket in order with whether it would be granted cores.
pub fn may_start(name: &str, queue: &[(&str, bool)], now_ms: i64) -> bool {
    let Some(first) = queue.iter().position(|(_, fits)| *fits) else { return false };
    queue[first].0 == name && queue[..first].iter().all(|(ahead, _)| waited_under(ahead, BYPASS_MAX_MS, now_ms))
}
