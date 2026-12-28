//! A shared build: one compile for several queued builds, whose sources stay closed until the last of them has started.
//!
//! The record stands among the holds as `slot-<leader's ticket>-round`, so every writer's edit waits for it. It names the
//! members and whose turn it is. The leader compiles; when its own cargo is past the sources, the turn goes to the next
//! member, whose cargo then finds everything compiled. The last one deletes the record. Its `pid` is the process whose turn
//! it is, so it is gone for every reader once that process is.

use std::collections::BTreeSet;
use std::io;
use std::thread;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_broker::lock::hostname;
use kit_broker::slots::build_slot_store::{read_rec, SLOT_PREFIX};
use kit_broker::slots::cargo_scope_dirs::NOT_COMPILED_MARK;
use kit_broker::slots::cargo_targets::Targets;
use kit_broker::slots::command_text::command_text;
use kit_broker::slots::iso_time::{date_parse, iso_string};
use kit_broker::slots::queue_order::{arrival_ms, live_tickets, text};
use kit_broker::slots::slot_write::{discard, rewrite_record, write_record};
use kit_broker::slots::wait_reason::{same_folder, COMPILING};
use serde_json::{json, Map, Value};

use crate::machine::{now_ms, Machine, Seen};
use crate::origin::started_by;
use crate::share::Share;

/// Members whose targets the leader compiles beside its own: it waits for them inside its caller's time limit.
const MOST_ADDED: usize = 4;
/// While a member asked this short a time ago the leader waits for more of them, `GATHER_MS` at most. The sources are closed.
const JUST_ASKED_MS: i64 = 250;
const GATHER_MS: i64 = 1000;
const GATHER_POLL: Duration = Duration::from_millis(25);
/// A member that does not take its turn in this time is passed over.
const CLAIM_MS: i64 = 10_000;
/// How long the members may take from the end of the compile on.
const PASSING_MS: i64 = 90_000;

pub fn is_round(hold: &Value) -> bool {
    hold.get("round").is_some_and(|round| !round.is_null())
}

fn members(record: &Value) -> Vec<&str> {
    record.get("members").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect()
}

fn number(record: &Value, key: &str) -> Option<i64> {
    record.get(key).and_then(Value::as_i64)
}

/// The round the queued build `ticket` is a member of.
pub fn round_of<'a>(holds: &'a [Value], ticket: &str) -> Option<&'a Value> {
    holds.iter().find(|hold| is_round(hold) && members(hold).contains(&ticket))
}

/// Whether the turn is `ticket`'s and not taken yet.
pub fn is_on_turn(record: &Value, ticket: &str) -> bool {
    text(record, "turn") == ticket && record["claimed"] != true
}

/// The round `ticket` waits out: one of its folder that it is no member of, or whose turn is another's.
pub fn blocking_round<'a>(holds: &'a [Value], ticket: &Value) -> Option<&'a Value> {
    let name = text(ticket, "name");
    holds.iter().find(|hold| is_round(hold) && same_folder(text(hold, "folder"), text(ticket, "targetDir")) && !is_on_turn(hold, name))
}

/// Gives the turn to the next member still in the queue. True when there is none, which ends the round.
fn pass_on(dir: &str, path: &str, mut record: Value, tickets: &[Value], now_ms: i64) -> bool {
    let after = members(&record).iter().position(|name| *name == text(&record, "turn")).map_or(0, |at| at + 1);
    let next = members(&record).into_iter().skip(after).find_map(|name| tickets.iter().find(|ticket| text(ticket, "name") == name)).cloned();
    let Some(next) = next else { return discard(path) };
    record["turn"] = next["name"].clone();
    record["pid"] = next["pid"].clone();
    record["turnAt"] = now_ms.into();
    record["claimed"] = false.into();
    if number(&record, "passUntil").is_none() {
        record["passUntil"] = (now_ms + PASSING_MS).into();
    }
    rewrite_record(dir, path, &record);
    false
}

fn passes_too_long(record: &Value, now_ms: i64) -> bool {
    number(record, "passUntil").is_some_and(|until| now_ms >= until)
}

fn is_silent(record: &Value, now_ms: i64) -> bool {
    record["claimed"] != true && number(record, "turnAt").is_some_and(|at| now_ms - at >= CLAIM_MS)
}

/// Whether `tidy` has something to do.
pub fn needs_tidying(holds: &[Value], now_ms: i64) -> bool {
    holds.iter().any(|hold| is_round(hold) && (passes_too_long(hold, now_ms) || is_silent(hold, now_ms)))
}

/// Ends a round whose passing took too long, and passes over a member that did not take its turn. Every waiting build does
/// this, so no round needs a watcher of its own. The caller has the turn to take cores and read `holds` since: a member may
/// take its place in the round at the same moment.
pub fn tidy(dir: &str, holds: &[Value], tickets: &[Value], now_ms: i64) {
    for record in holds.iter().filter(|hold| is_round(hold)) {
        let path = jspath::join(Style::native(), &[dir, text(record, "name")]);
        if passes_too_long(record, now_ms) {
            discard(&path);
        } else if is_silent(record, now_ms) {
            let mut record = record.clone();
            if let Some(fields) = record.as_object_mut() {
                fields.remove("name");
            }
            pass_on(dir, &path, record, tickets, now_ms);
        }
    }
}

/// One build's part in a round. Letting go of it before its cargo is past the sources ends the round for all.
pub struct Round {
    dir: String,
    queue: String,
    path: String,
    ticket: String,
    pub id: String,
    /// The builds the round began with, the leader among them.
    pub size: usize,
    pub leads: bool,
    /// The paths any of its builds compiles.
    pub scope: Vec<String>,
    /// When its record closed the sources.
    closed_ms: i64,
    is_over: bool,
    /// This build ended it, so the sources opened with it.
    ended_it: bool,
}

/// What a round compiles.
struct Plan {
    members: Vec<Value>,
    targets: BTreeSet<String>,
}

impl Plan {
    /// The queued builds that share with `ticket`, but those an earlier edit holds back.
    fn of(seen: &Seen, ticket: &str, share: &Share) -> Plan {
        let mut plan = Plan { members: Vec::new(), targets: share.targets.clone() };
        let mut added = 0;
        for one in seen.tickets.iter().filter(|one| text(one, "name") != ticket && !seen.parked.iter().any(|name| name == text(one, "name"))) {
            let Some(asked) = share.asked_by(one) else { continue };
            if !asked.is_subset(&plan.targets) {
                if added == MOST_ADDED {
                    continue;
                }
                added += 1;
                plan.targets.extend(asked);
            }
            plan.members.push(one.clone());
        }
        plan
    }

    /// Whether one of them asked just now, so more may be about to.
    fn is_gathering(&self, now_ms: i64) -> bool {
        self.members.iter().filter_map(|one| arrival_ms(text(one, "name"))).any(|asked| now_ms - asked < JUST_ASKED_MS)
    }

    /// The paths any of them compiles. A path marked as not compiled is one for all of them.
    fn scope(&self, own: &Map<String, Value>) -> Vec<String> {
        let list = |record: &Value| -> Vec<String> { record.as_array().into_iter().flatten().filter_map(|path| path.as_str().map(str::to_string)).collect() };
        let all: Vec<Vec<String>> = own.get("scope").into_iter().chain(self.members.iter().filter_map(|one| one.get("scope"))).map(list).collect();
        let paths: BTreeSet<&String> = all.iter().flatten().filter(|path| !path.starts_with(NOT_COMPILED_MARK) || all.iter().all(|scope| scope.contains(path))).collect();
        paths.into_iter().cloned().collect()
    }

    fn record(&self, ticket: &str, share: &Share, own: &Map<String, Value>, machine: &Machine) -> Value {
        let mut via = Map::new();
        for one in own.get("scopeVia").into_iter().chain(self.members.iter().filter_map(|one| one.get("scopeVia"))) {
            via.extend(one.as_object().cloned().unwrap_or_default());
        }
        let call = share.compile_call(&self.targets);
        let mut names = vec![ticket];
        names.extend(self.members.iter().map(|one| text(one, "name")));
        let now = now_ms();
        let mut record = json!({
            "round": ticket, "v": 1, "writer": format!("round|{ticket}"), "label": command_text(&call, share.sub), "cwd": machine.cwd,
            "by": started_by(machine.env), "pid": std::process::id(), "host": hostname(), "ts": iso_string(now), "jobs": 1,
            "folder": own.get("targetDir"), "scope": self.scope(own), "scopeVia": via, "phase": COMPILING,
            "members": names, "turn": ticket, "turnAt": now, "claimed": true,
        });
        if let Some(targets) = Targets::selected_by(&call) {
            record["targets"] = targets.to_value();
        }
        record
    }
}

impl Round {
    /// Opens a round for the build that holds the cores as `ticket`, when others wait that share its compile; with it the
    /// call that compiles for them, `None` when the build's own command does. `own` is what its ticket carries.
    pub fn open(machine: &Machine, ticket: &str, share: &Share, own: &Map<String, Value>) -> io::Result<Option<(Round, Option<Vec<String>>)>> {
        if Plan::of(&machine.look()?, ticket, share).members.is_empty() {
            return Ok(None);
        }
        // Letting go of it deletes the record, whatever goes wrong from here on.
        let mut round = Round {
            dir: machine.dir.clone(),
            queue: machine.queue.clone(),
            path: jspath::join(Style::native(), &[&machine.dir, &format!("{SLOT_PREFIX}{ticket}-round")]),
            ticket: ticket.to_string(),
            id: ticket.to_string(),
            size: 0,
            leads: true,
            scope: Vec::new(),
            closed_ms: now_ms(),
            is_over: false,
            ended_it: false,
        };
        let mut last: Option<Vec<String>> = None;
        // An edit opens its window, then reads the holds; this writes its record, then reads the windows. So the members are
        // those no edit holds back once the record stands.
        loop {
            let plan = Plan::of(&machine.look()?, ticket, share);
            if plan.members.is_empty() {
                return Ok(None);
            }
            let names: Vec<String> = plan.members.iter().map(|one| text(one, "name").to_string()).collect();
            if last.as_ref() == Some(&names) {
                let now = now_ms();
                if now - round.closed_ms < GATHER_MS && plan.is_gathering(now) {
                    thread::sleep(GATHER_POLL);
                    continue;
                }
                round.size = names.len() + 1;
                round.scope = plan.scope(own);
                return Ok(Some((round, (plan.targets != share.targets).then(|| share.compile_call(&plan.targets)))));
            }
            write_record(&machine.dir, &round.path, &plan.record(ticket, share, own, machine))?;
            last = Some(names);
        }
    }

    /// Takes the turn of `ticket` in the round `record`; `None` when that is over or the turn another's by now.
    pub fn claim(machine: &Machine, ticket: &str, record: &Value) -> Option<Round> {
        let path = jspath::join(Style::native(), &[&machine.dir, text(record, "name")]);
        let round = Round {
            dir: machine.dir.clone(),
            queue: machine.queue.clone(),
            path,
            ticket: ticket.to_string(),
            id: text(record, "round").to_string(),
            size: members(record).len(),
            leads: false,
            scope: crate::window_gate::scope_of(record).unwrap_or_default().into_iter().map(str::to_string).collect(),
            closed_ms: date_parse(text(record, "ts")).unwrap_or_else(now_ms),
            is_over: false,
            ended_it: false,
        };
        let mut record = round.own_record()?;
        record["claimed"] = true.into();
        record["pid"] = std::process::id().into();
        rewrite_record(&round.dir, &round.path, &record).then_some(round)
    }

    /// The record while the turn is this build's.
    fn own_record(&self) -> Option<Value> {
        read_rec(&self.path).filter(|record| text(record, "turn") == self.ticket)
    }

    /// This build's cargo has read the sources: the next one's turn.
    pub fn pass(&mut self) {
        if !std::mem::replace(&mut self.is_over, true) {
            let now = now_ms();
            match (self.own_record(), live_tickets(&self.queue, now)) {
                (Some(record), Ok(tickets)) => self.ended_it = pass_on(&self.dir, &self.path, record, &tickets, now),
                (Some(_), Err(_)) => self.ended_it = discard(&self.path),
                (None, _) => {}
            }
        }
    }

    /// How long the sources were closed when this build ended the round at `now_ms`; `None` when it did not.
    pub fn closed_for(&self, now_ms: i64) -> Option<i64> {
        self.ended_it.then(|| now_ms - self.closed_ms)
    }

    /// Opens the sources at once; the members queue like any build.
    pub fn end(&mut self) {
        if !std::mem::replace(&mut self.is_over, true) && self.own_record().is_some() {
            self.ended_it = discard(&self.path);
        }
    }
}

impl Drop for Round {
    fn drop(&mut self) {
        self.end();
    }
}
