//! Whether a queued build waits for another writer's edit (scripts/broker/build-window-gate.mjs). It waits for the edits in
//! its scope that were under way when it asked, for one turn on the file a crate is known to fail in, and for a quiet time
//! after the last edit it waited for; it holds no cores meanwhile, and the queue goes on without it.

use std::io;
use std::thread;
use std::time::Duration;

use kit_broker::js_value;
use kit_broker::slots::admitted_edit::{marks_in, MARK_S};
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_broker::slots::write_window::{blocking_windows, landed_at, Place, START_WAIT_S};
use serde_json::Value;

use crate::edits_first::{EditsFirst, YIELDS};
use crate::fix_turn::fix_turn_window;
use crate::machine::now_ms;
use crate::queue::Outcome;

const MS_PER_SECOND: i64 = 1000;
pub const START_WAIT_MS: i64 = START_WAIT_S as i64 * MS_PER_SECOND;
const LANDING_POLL: Duration = Duration::from_millis(25);
/// The one fixed length of the quiet time after the last edit a build waited for has landed. A writer's next edit mostly
/// comes within it: 88 of 100 in MarbleQuest's write ledger, and 54 of 100 of those sent in a later message, where twice
/// the length adds only 6 more.
pub const QUIET_MS: i64 = 15_000;
/// The ticket field that tells the other runners when a build's quiet time ends.
pub const QUIET_UNTIL: &str = "quietUntil";
/// Quiet times that end this close to one another count as ending together.
pub const QUIET_ENDS_TOGETHER_MS: i64 = 1000;

/// The paths a ticket or hold compiles, `None` when it names none.
pub fn scope_of(record: &Value) -> Option<Vec<&str>> {
    Some(record.get("scope")?.as_array()?.iter().filter_map(Value::as_str).collect())
}

/// Whether the queued `ticket` waits for an edit. One marked `waitedOut` has waited its limit and stands in line.
pub fn parked_on(ticket: &Value, now_ms: i64, at: Place) -> io::Result<bool> {
    if js_value::truthy(ticket.get(YIELDS)) {
        return Ok(true);
    }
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

/// Waits with the hold written, and its round's record, for the edits the write guard let through before it, whoever makes
/// them: `kit_broker::slots::admitted_edit` says why none is missed. An edit that waits has no mark and holds nothing here.
pub fn wait_for_admitted(scope: &[String], at: Place, out: &mut Outcome) {
    let scope: Vec<&str> = scope.iter().map(String::as_str).collect();
    let begun = now_ms();
    loop {
        let now = now_ms();
        let marks = marks_in(&scope, now, at).unwrap_or_else(|error| {
            eprintln!("[build-budget] the edits on their way cannot be read, so the build starts without waiting for them: {error}");
            Vec::new()
        });
        if marks.is_empty() || now - begun >= MARK_S * MS_PER_SECOND {
            return;
        }
        for mark in &marks {
            if out.waits_for(mark) {
                eprintln!("[build-budget] an edit to {} is landing; the compile starts after it, at most {MARK_S} s from now", text(mark, "file"));
            }
        }
        thread::sleep(LANDING_POLL);
        out.waited.admitted = now_ms() - begun;
    }
}

/// The gate of one build, which counts its wait from when it was first parked. Once the last edit that was under way when
/// it asked has landed, the build leaves the change `quiet_ms` to finish: edits land meanwhile and none of them moves the
/// end.
pub struct StartGate<'a> {
    pub scope: &'a [&'a str],
    pub writer: &'a str,
    pub asked_ms: i64,
    pub cap_ms: i64,
    quiet_ms: i64,
    since: Option<i64>,
    /// The `(file, writer)` of the edits it was last seen to wait for.
    awaited: Vec<(String, String)>,
    landed_ms: Option<i64>,
    quiet_until: Option<i64>,
    first: EditsFirst,
    yields: bool,
}

impl<'a> StartGate<'a> {
    pub fn new(scope: &'a [&'a str], writer: &'a str, asked_ms: i64, cap_ms: i64, quiet_ms: i64) -> StartGate<'a> {
        let (first, yields) = (EditsFirst::default(), false);
        StartGate { scope, writer, asked_ms, cap_ms, quiet_ms, since: None, awaited: Vec::new(), landed_ms: None, quiet_until: None, first, yields }
    }

    /// Lets waiting edits and the fix of a broken crate go first (`edits_first`).
    pub fn edits_first(mut self, on: bool) -> StartGate<'a> {
        self.first.on = on;
        self
    }

    /// Whether the last reading stood aside for an edit.
    pub fn yields(&self) -> bool {
        self.yields
    }

    /// The edit the build waits for, `None` once there is none or it has waited `cap_ms`.
    pub fn window(&mut self, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
        let blocking = blocking_windows(self.scope, self.writer, self.asked_ms, now_ms, at)?;
        self.follow(&blocking, now_ms, at);
        let ahead = self.first.window(self.scope, now_ms, at)?;
        self.yields = ahead.is_some();
        if ahead.is_some() {
            return Ok(ahead);
        }
        if let Some(fix) = fix_turn_window(self.scope, self.writer, now_ms, at)? {
            return Ok(Some(fix));
        }
        let Some(first) = blocking.into_iter().next() else { return Ok(None) };
        let since = *self.since.get_or_insert(now_ms);
        Ok((now_ms - since < self.cap_ms).then_some(first))
    }

    /// Notes which awaited edits landed, and starts the quiet time when none is left.
    fn follow(&mut self, blocking: &[Value], now_ms: i64, at: Place) {
        let still: Vec<(String, String)> = blocking.iter().map(|edit| (text(edit, "file").to_string(), text(edit, "writer").to_string())).collect();
        for (file, writer) in self.awaited.iter().filter(|edit| !still.contains(edit)) {
            self.landed_ms = self.landed_ms.max(landed_at(file, writer, self.asked_ms, now_ms, at));
        }
        self.awaited = still;
        if self.awaited.is_empty() && self.quiet_ms > 0 {
            if let Some(landed) = self.landed_ms.take() {
                self.quiet_until = Some(landed + self.quiet_ms);
            }
        }
    }

    /// When the quiet time now running ends.
    pub fn quiet_until(&self, now_ms: i64) -> Option<i64> {
        self.quiet_until.filter(|until| *until > now_ms)
    }

    /// Gives up the rest of the quiet time.
    pub fn end_quiet(&mut self) {
        self.quiet_until = None;
    }
}
