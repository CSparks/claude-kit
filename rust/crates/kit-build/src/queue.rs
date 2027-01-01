//! A build's wait for cores (scripts/broker/build-slot.mjs). Builds that do not fit queue in arrival order; the first that
//! fits starts. A build whose files another writer is editing, or whose folder another build compiles into, stays in the
//! queue without holding up the others.

use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_broker::lock::hostname;
use kit_broker::slots::grant_turn::{GrantTurn, TURN_WAIT};
use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::queue_order::{may_start, text};
use kit_broker::slots::slot_write::{discard, write_record};
use serde_json::{json, Map, Value};

use crate::edits_first::{self, YIELDS};
use crate::long_hold::report_long_hold;
use crate::machine::{now_ms, patiently, Machine, Seen};
use crate::origin::started_by;
use crate::replaced;
use crate::round::{is_on_turn, needs_tidying, round_of, tidy, Round};
use crate::share;
use crate::slot::Slot;
use crate::window_gate::{parked_on, StartGate, MOST_ON_MARKS_MS, QUIET_UNTIL};

const POLL: Duration = Duration::from_millis(500);
const MS_PER_SECOND: i64 = 1000;

/// A build that asks for cores.
pub struct Request<'a> {
    /// The name of its ticket, from `ticket_name`.
    pub ticket: String,
    pub label: &'a str,
    pub jobs: i64,
    /// What it compiles: `scope`, `targetDir`, `writer`, `kind` and the rest a ticket and its hold carry.
    pub meta: Map<String, Value>,
    /// How long it waits for one edit to land.
    pub park_cap_ms: i64,
    /// How long it gives the change to finish once the last edit it waited for has landed; 0 for no quiet time.
    pub quiet_ms: i64,
}

/// What a waiting build tells its caller.
pub trait Waiting {
    /// Asked at each reading that did not start the build; true ends the wait. `parked_ms` is what of it went to edits.
    fn gives_up(&mut self, seen: &Seen, parked_ms: i64) -> bool;
    /// Another writer's edit holds the start for the first time.
    fn parked(&mut self, window: &Value);
    /// How long edits let through may still hold it.
    fn marks_left_ms(&self) -> i64 {
        MOST_ON_MARKS_MS
    }
}

/// Where a wait went, in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Waited {
    pub folder: i64,
    pub edit: i64,
    pub cores: i64,
    pub memory: i64,
    /// With its cores already held, for edits let through before that to land.
    pub admitted: i64,
    /// In the quiet time after an edit it waited for, with nothing else in its way.
    pub quiet: i64,
}

impl Waited {
    pub fn total(&self) -> i64 {
        self.folder + self.edit + self.cores + self.memory + self.admitted + self.quiet
    }
}

/// How the wait ended.
pub struct Outcome {
    /// `None` when the caller gave up.
    pub slot: Option<Slot>,
    /// Its turn in a round that compiled for it.
    pub round: Option<Round>,
    /// It was a member of a round that ended before its turn: the compile failed, or the round took too long. Sharing again
    /// would compile the same fault twice for each of them.
    pub was_left: bool,
    pub ticket: String,
    pub asked_ms: i64,
    pub waited: Waited,
    /// How long it stood aside for edits let through.
    pub on_marks_ms: i64,
    /// The edits it waited for, each `{ writer, file }`.
    pub edits: Vec<Value>,
}

impl Outcome {
    /// Notes one more edit the build waits for; false when it is known.
    pub fn waits_for(&mut self, record: &Value) -> bool {
        let edit = json!({ "writer": record["writer"], "file": record["file"] });
        let is_new = !self.edits.contains(&edit);
        if is_new {
            self.edits.push(edit);
        }
        is_new
    }
}

/// The ticket of this process, deleted when it is let go.
struct Ticket {
    dir: String,
    path: String,
    name: String,
    record: Map<String, Value>,
}

impl Ticket {
    fn write(&self) -> io::Result<()> {
        write_record(&self.dir, &self.path, &Value::Object(self.record.clone()))
    }

    /// Tells the other runners of the queue when this build's quiet time ends, or that it has none.
    fn note_quiet(&mut self, until: Option<i64>) -> io::Result<bool> {
        if self.record.get(QUIET_UNTIL).and_then(Value::as_i64) == until {
            return Ok(false);
        }
        match until {
            Some(until) => self.record.insert(QUIET_UNTIL.into(), until.into()),
            None => self.record.remove(QUIET_UNTIL),
        };
        self.write().map(|()| until.is_some())
    }

    /// Tells the queue and the edit guard whether this build stands aside for an edit.
    fn note_yield(&mut self, yields: bool) -> io::Result<()> {
        if self.record.contains_key(YIELDS) == yields {
            return Ok(());
        }
        if yields {
            self.record.insert(YIELDS.into(), true.into());
        } else {
            self.record.remove(YIELDS);
        }
        self.write()
    }

    /// Takes back that others may compile for this build.
    fn stands_alone(&mut self) -> io::Result<()> {
        for field in [share::KEY, share::TARGETS] {
            self.record.remove(field);
        }
        self.write()
    }

    /// The record with its name, as readers of the queue see it.
    fn named(&self) -> Value {
        let mut record = self.record.clone();
        record.insert("name".into(), self.name.clone().into());
        Value::Object(record)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        discard(&self.path);
    }
}

enum Cause {
    Folder,
    Edit,
    Cores,
    Memory,
    Quiet,
}

/// Why the build stays queued. A quiet time counts only when nothing else is in the way, as what it added.
fn cause(seen: &Seen, ticket: &Value, own: &str, window: bool, quiet: bool) -> Cause {
    let room = seen.room();
    if window {
        Cause::Edit
    } else if quiet && !seen.is_idle(ticket, own) && seen.grant(ticket) > 0 {
        Cause::Quiet
    } else if seen.is_idle(ticket, own) {
        Cause::Folder
    } else if seen.grant(ticket) == 0 && seen.limits.budget - room.taken() > room.memory_cores() as i64 {
        Cause::Memory
    } else {
        Cause::Cores
    }
}

/// The cores the build of `ticket` would get now if no edit were under way.
fn granted_now(seen: &Seen, ticket: &Value, name: &str) -> i64 {
    if seen.is_idle(ticket, name) {
        return 0;
    }
    let line: Vec<(&str, bool)> = seen.tickets.iter().filter(|t| text(t, "name") == name || !seen.is_idle(t, name)).map(|t| (text(t, "name"), seen.grant(t) > 0)).collect();
    if may_start(name, &line, seen.now_ms) { seen.grant(ticket) } else { 0 }
}

/// Waits until this build holds cores, or `waiting` gives up.
pub fn acquire(machine: &Machine, request: Request, waiting: &mut dyn Waiting) -> io::Result<Outcome> {
    let asked_ms = now_ms();
    let mut record = request.meta;
    record.insert("pid".into(), std::process::id().into());
    record.insert("host".into(), hostname().into());
    record.insert("label".into(), request.label.into());
    record.insert("cwd".into(), machine.cwd.into());
    record.insert("jobs".into(), request.jobs.max(1).into());
    record.insert("ts".into(), iso_string(asked_ms).into());
    let held = record.clone();
    record.insert("elastic".into(), true.into());
    let line = machine.look()?.tickets;
    let name = match replaced::place_of(&line, &Value::Object(record.clone())) {
        Some(earlier) => format!("{earlier}-{}", std::process::id()),
        None => request.ticket,
    };
    let mut ticket = Ticket { dir: machine.dir.clone(), path: jspath::join(Style::native(), &[&machine.queue, &name]), name: name.clone(), record };
    ticket.write()?;

    let own = Value::Object(held.clone());
    let scope = crate::window_gate::scope_of(&own).unwrap_or_default();
    let first = edits_first::is_on(machine);
    let mut gate = StartGate::new(&scope, text(&own, "writer"), asked_ms, request.park_cap_ms, request.quiet_ms).edits_first(first).most_on_marks(waiting.marks_left_ms());
    let mut out = Outcome { slot: None, round: None, was_left: false, ticket: name.clone(), asked_ms, waited: Waited::default(), on_marks_ms: 0, edits: Vec::new() };
    let mut read_at = asked_ms;
    let mut last: Option<Cause> = None;
    let mut is_member = false;
    // Whoever may start, or finds a round to put right, takes the turn and looks again before it acts. While others keep the
    // turn it waits like any build.
    let mut turn: Option<GrantTurn> = None;
    loop {
        // A runner that read the ticket while it was written anew may have deleted it.
        if !Path::new(&ticket.path).exists() {
            ticket.write()?;
        }
        let seen = machine.look()?;
        let spent = seen.now_ms - read_at;
        read_at = seen.now_ms;
        match last {
            Some(Cause::Folder) => out.waited.folder += spent,
            Some(Cause::Edit) => out.waited.edit += spent,
            Some(Cause::Memory) => out.waited.memory += spent,
            Some(Cause::Cores) => out.waited.cores += spent,
            Some(Cause::Quiet) => out.waited.quiet += spent,
            None => {}
        }
        if needs_tidying(&seen.holds, seen.now_ms) {
            if turn.is_some() {
                tidy(&machine.dir, &seen.holds, &seen.tickets, seen.now_ms);
            } else {
                turn = GrantTurn::take(&machine.dir, TURN_WAIT)?;
                if turn.is_some() {
                    continue;
                }
            }
        }
        // A member waits for its turn alone: the round compiled for it, and every edit waits for the round.
        if let Some(record) = round_of(&seen.holds, &name) {
            is_member = true;
            gate.end_mark_time();
            let named = ticket.named();
            let granted = if is_on_turn(record, &name) && seen.lock_of(&named).is_none() { seen.grant_on_turn(&named) } else { 0 };
            if granted > 0 {
                if turn.is_some() {
                    out.round = Round::claim(machine, &name, record);
                    if out.round.is_none() {
                        // The next look finds this build outside the round, where it waits for edits on their way like any.
                        turn = None;
                        continue;
                    }
                    out.slot = Some(Slot::take(&machine.dir, &name, held, granted, &started_by(machine.env))?);
                    return Ok(out);
                }
                turn = GrantTurn::take(&machine.dir, TURN_WAIT)?;
                if turn.is_some() {
                    continue;
                }
            }
            turn = None;
            last = Some(Cause::Folder);
            if waiting.gives_up(&seen, out.waited.edit) {
                return Ok(out);
            }
            thread::sleep(POLL);
            continue;
        }
        if std::mem::take(&mut is_member) {
            out.was_left = true;
            ticket.stands_alone()?;
        }
        let window = patiently(|| gate.window(seen.now_ms, machine.place()))?;
        out.on_marks_ms = gate.on_marks_ms();
        ticket.note_yield(gate.yields())?;
        if let Some(window) = &window {
            if out.edits.is_empty() {
                waiting.parked(window);
            }
            out.waits_for(window);
        } else if patiently(|| parked_on(&ticket.named(), seen.now_ms, machine.place()))? {
            // The edit still stands, so the wait for it reached its limit and this build is in line again.
            ticket.record.insert("waitedOut".into(), true.into());
            ticket.write()?;
        }
        let quiet = gate.quiet_until(seen.now_ms).filter(|_| window.is_none());
        if ticket.note_quiet(quiet)? {
            eprintln!(
                "[build-budget] the edit it waited for has landed; the start waits {} s for the rest of that change, and later edits do not extend that",
                request.quiet_ms / MS_PER_SECOND
            );
        }
        let named = ticket.named();
        if let Some(blocker) = seen.lock_of(&named) {
            report_long_hold(&machine.dir, blocker, &seen.tickets, seen.now_ms);
        }
        let granted = granted_now(&seen, &named, &name);
        if granted == 0 {
            gate.end_mark_time();
        }
        if window.is_none() && quiet.is_none() {
            if granted > 0 && turn.is_none() {
                turn = GrantTurn::take(&machine.dir, TURN_WAIT)?;
                if turn.is_some() {
                    continue;
                }
            } else if granted > 0 {
                let mut slot = Slot::take(&machine.dir, &name, held.clone(), granted, &started_by(machine.env))?;
                turn = None;
                // An edit opens its window, then reads the holds; a build writes its hold, then reads the windows. One of the
                // two always sees the other.
                if patiently(|| gate.window(now_ms(), machine.place()))?.is_none() {
                    out.slot = Some(slot);
                    return Ok(out);
                }
                slot.release();
                continue;
            }
        }
        turn = None;
        last = Some(cause(&seen, &named, &name, window.is_some(), quiet.is_some()));
        if waiting.gives_up(&seen, out.waited.edit) {
            // A quiet time never costs a build its turn: it ends here, and the build looks once more.
            if quiet.is_none() {
                return Ok(out);
            }
            gate.end_quiet();
            continue;
        }
        thread::sleep(POLL);
    }
}
