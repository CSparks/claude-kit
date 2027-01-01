//! Whether a queued build waits for another writer's edit (scripts/broker/build-window-gate.mjs). It waits for the edits in
//! its scope that were under way when it asked, for those let through and not landed, for one turn on the file a crate is
//! known to fail in, and for a quiet time after the last edit it waited for; it holds no cores meanwhile, and the queue goes
//! on without it.

use std::io;
use std::thread;
use std::time::Duration;

use kit_broker::js_value;
use kit_broker::slots::admitted_edit::{is_message_mark, marks_in, ADMITTED, MARK_S};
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
/// How long a build stands aside for edits let through, however often it asks for cores. Every message sets marks of its
/// own, so without an end one writer's steady edits would keep the build from ever starting.
pub const MOST_ON_MARKS_MS: i64 = 30_000;
/// The ticket field that tells the other runners when a build's quiet time ends.
pub const QUIET_UNTIL: &str = "quietUntil";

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
/// The mark of a message whose next edit may wait for this hold is waited for while `left_ms` lasts.
pub fn wait_for_admitted(scope: &[String], at: Place, out: &mut Outcome, left_ms: &mut i64) {
    let scope: Vec<&str> = scope.iter().map(String::as_str).collect();
    let (begun, waited_before, may_wait_ms) = (now_ms(), out.waited.admitted, *left_ms);
    loop {
        let now = now_ms();
        let waited = now - begun;
        let mut marks = marks_in(&scope, now, at).unwrap_or_else(|error| {
            eprintln!("[build-budget] the edits on their way cannot be read, so the build starts without waiting for them: {error}");
            Vec::new()
        });
        marks.retain(|mark| !is_message_mark(mark) || waited < may_wait_ms);
        if marks.is_empty() || waited >= MARK_S * MS_PER_SECOND {
            *left_ms = (may_wait_ms - waited).max(0);
            return;
        }
        for mark in &marks {
            if out.waits_for(mark) {
                eprintln!("[build-budget] an edit to {} is landing; the compile starts after it, at most {MARK_S} s from now", text(mark, "file"));
            }
        }
        thread::sleep(LANDING_POLL);
        out.waited.admitted = waited_before + now_ms() - begun;
    }
}

/// Whether a message some of whose edits in `scope` are let through has more to land.
pub fn edits_on_their_way(scope: &[String], at: Place) -> bool {
    let scope: Vec<&str> = scope.iter().map(String::as_str).collect();
    marks_in(&scope, now_ms(), at).is_ok_and(|marks| marks.iter().any(is_message_mark))
}

/// Waits, holding nothing, until those edits have landed or `left_ms` is used up, and takes what it waited from that; how
/// long it waited. The next edit of a message is then not held by the build that waits for it (KIT-T2592).
pub fn await_edits(scope: &[String], at: Place, left_ms: &mut i64) -> i64 {
    let begun = now_ms();
    let mut waited = 0;
    while waited < *left_ms && edits_on_their_way(scope, at) {
        thread::sleep(LANDING_POLL);
        waited = now_ms() - begun;
    }
    *left_ms = (*left_ms - waited).max(0);
    waited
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
    /// The `(file, writer, admitted)` of the edits it was last seen to wait for.
    awaited: Vec<(String, String, bool)>,
    landed_ms: Option<i64>,
    /// One of the edits that landed had been let through, so its message may have more to send.
    admitted_landed: bool,
    /// It has had the quiet time of such an edit, or waited its most for them; a later mark is waited out with the hold
    /// written.
    admitted_done: bool,
    /// When it last found such an edit under way.
    marked_at: Option<i64>,
    /// How long it has stood aside for them, and the most it may.
    on_marks_ms: i64,
    most_on_marks_ms: i64,
    quiet_until: Option<i64>,
    first: EditsFirst,
    yields: bool,
}

impl<'a> StartGate<'a> {
    pub fn new(scope: &'a [&'a str], writer: &'a str, asked_ms: i64, cap_ms: i64, quiet_ms: i64) -> StartGate<'a> {
        let (first, yields) = (EditsFirst::default(), false);
        let (awaited, admitted_landed, admitted_done) = (Vec::new(), false, false);
        let (marked_at, on_marks_ms, most_on_marks_ms) = (None, 0, MOST_ON_MARKS_MS);
        StartGate { scope, writer, asked_ms, cap_ms, quiet_ms, since: None, awaited, landed_ms: None, admitted_landed, admitted_done, marked_at, on_marks_ms, most_on_marks_ms, quiet_until: None, first, yields }
    }

    /// The most it stands aside for edits let through, where some of that time is used up already.
    pub fn most_on_marks(mut self, ms: i64) -> StartGate<'a> {
        self.most_on_marks_ms = ms;
        self
    }

    pub fn on_marks_ms(&self) -> i64 {
        self.on_marks_ms
    }

    /// Something else than an edit let through keeps the build from starting, so the time from the last reading to the next
    /// is not time spent on one.
    pub fn end_mark_time(&mut self) {
        self.marked_at = None;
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

    /// The edit the build waits for, `None` once there is none or it has waited `cap_ms`. An edit let through and not yet
    /// landed is waited for here, with no hold written, so the next edit of its message is let through too.
    pub fn window(&mut self, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
        let mut blocking = blocking_windows(self.scope, self.writer, self.asked_ms, now_ms, at)?;
        let waiting = blocking.len();
        if !self.admitted_done {
            let marks = marks_in(self.scope, now_ms, at)?;
            self.on_marks_ms += self.marked_at.take().map_or(0, |found| now_ms - found);
            if !marks.is_empty() && self.on_marks_ms >= self.most_on_marks_ms {
                self.admitted_done = true;
                // None of them landed: no quiet time follows.
                self.awaited.retain(|(_, _, admitted)| !admitted);
            } else if !marks.is_empty() {
                self.marked_at = Some(now_ms);
                blocking.extend(marks);
            }
        }
        self.follow(&blocking, now_ms, at);
        let ahead = self.first.window(self.scope, now_ms, at)?;
        self.yields = ahead.is_some();
        if waiting > 0 || ahead.is_some() {
            self.end_mark_time();
        }
        if ahead.is_some() {
            return Ok(ahead);
        }
        if let Some(fix) = fix_turn_window(self.scope, self.writer, now_ms, at)? {
            self.end_mark_time();
            return Ok(Some(fix));
        }
        let Some(first) = blocking.into_iter().next() else { return Ok(None) };
        let since = *self.since.get_or_insert(now_ms);
        let waits = now_ms - since < self.cap_ms;
        // Other runners see no window for a mark, so the ticket says this build stands aside.
        self.yields = waits && waiting == 0;
        Ok(waits.then_some(first))
    }

    /// Notes which awaited edits landed, and starts the quiet time when none is left.
    fn follow(&mut self, blocking: &[Value], now_ms: i64, at: Place) {
        let entry = |edit: &Value| (text(edit, "file").to_string(), text(edit, "writer").to_string(), text(edit, "kind") == ADMITTED);
        let still: Vec<(String, String, bool)> = blocking.iter().map(entry).collect();
        for (file, writer, admitted) in self.awaited.iter().filter(|edit| !still.contains(edit)) {
            // A mark leaves no record of its landing: the reading that finds it gone stands for it.
            let landed = if *admitted { Some(now_ms) } else { landed_at(file, writer, self.asked_ms, now_ms, at) };
            self.admitted_landed |= *admitted;
            self.landed_ms = self.landed_ms.max(landed);
        }
        self.awaited = still;
        if self.awaited.is_empty() && self.quiet_ms > 0 {
            if let Some(landed) = self.landed_ms.take() {
                self.quiet_until = Some(landed + self.quiet_ms);
                self.admitted_done |= self.admitted_landed;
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
