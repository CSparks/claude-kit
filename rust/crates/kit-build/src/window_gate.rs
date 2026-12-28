//! Whether a queued build waits for another writer's edit (scripts/broker/build-window-gate.mjs). It waits for the edits in
//! its scope that were under way when it asked, and for one turn on the file a crate is known to fail in; it holds no
//! cores meanwhile, and the queue goes on without it.

use std::io;

use kit_broker::js_value;
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_broker::slots::write_window::{blocking_windows, Place, START_WAIT_S};
use serde_json::Value;

use crate::fix_turn::fix_turn_window;

pub const START_WAIT_MS: i64 = START_WAIT_S as i64 * 1000;

/// The paths a ticket or hold compiles, `None` when it names none.
pub fn scope_of(record: &Value) -> Option<Vec<&str>> {
    Some(record.get("scope")?.as_array()?.iter().filter_map(Value::as_str).collect())
}

/// Whether the queued `ticket` waits for an edit. One marked `waitedOut` has waited its limit and stands in line.
pub fn parked_on(ticket: &Value, now_ms: i64, at: Place) -> io::Result<bool> {
    let Some(scope) = scope_of(ticket) else { return Ok(false) };
    let writer = text(ticket, "writer");
    let asked = date_parse(text(ticket, "ts"));
    if let Some(asked) = asked.filter(|_| !js_value::truthy(ticket.get("waitedOut"))) {
        if !blocking_windows(&scope, writer, asked, now_ms, at)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(fix_turn_window(&scope, writer, now_ms, at)?.is_some())
}

/// The gate of one build, which counts its wait from when it was first parked.
pub struct StartGate<'a> {
    pub scope: &'a [&'a str],
    pub writer: &'a str,
    pub asked_ms: i64,
    pub cap_ms: i64,
    since: Option<i64>,
}

impl<'a> StartGate<'a> {
    pub fn new(scope: &'a [&'a str], writer: &'a str, asked_ms: i64, cap_ms: i64) -> StartGate<'a> {
        StartGate { scope, writer, asked_ms, cap_ms, since: None }
    }

    /// The edit the build waits for, `None` once there is none or it has waited `cap_ms`.
    pub fn window(&mut self, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
        if let Some(fix) = fix_turn_window(self.scope, self.writer, now_ms, at)? {
            return Ok(Some(fix));
        }
        let Some(first) = blocking_windows(self.scope, self.writer, self.asked_ms, now_ms, at)?.into_iter().next() else { return Ok(None) };
        let since = *self.since.get_or_insert(now_ms);
        Ok((now_ms - since < self.cap_ms).then_some(first))
    }
}
