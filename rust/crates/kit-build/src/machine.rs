//! The machine as a queued build finds it: the budget, the holds, the tickets in line and who among them waits for what.

use std::cell::Cell;
use std::io;
use std::thread;
use std::time::Duration;

use kit_base::{process_table, Clock, Env};
use kit_broker::build_budget::{budget_config_path, limits, read_budget_config, Limits};
use kit_broker::build_probes::{commit_free_bytes, game_running};
use kit_broker::slots::build_grant::{Ask, Room};
use kit_broker::slots::build_slot_dir::{queue_dir, slot_dir};
use kit_broker::slots::build_slot_store::live_holds;
use kit_broker::slots::build_width::{width_mode, Width};
use kit_broker::slots::queue_order::{live_tickets, text};
use kit_broker::slots::readout::{describe_holder, format_snapshot};
use kit_broker::slots::wait_reason::{behind_same_folder, lock_holder, wait_reason};
use kit_broker::slots::write_window::Place;
use serde_json::Value;

use crate::round::{blocking_round, is_round};
use crate::window_gate::{parked_on, QUIET_ENDS_TOGETHER_MS, QUIET_UNTIL};

/// How often the queue is read before it counts as not readable, and the time between.
const LOOKS: usize = 8;
const LOOK_PAUSE: Duration = Duration::from_millis(250);
/// How long one answer to "does a game run" stands.
const GAME_READ_MS: i64 = 5000;

pub fn now_ms() -> i64 {
    Clock::system().now_ms
}

/// Reads something of the slot folder, again a few times when that fails: a build that waited long does not end for a file
/// nobody could read for a moment.
pub fn patiently<T>(mut read: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..LOOKS {
        if let Ok(found) = read() {
            return Ok(found);
        }
        thread::sleep(LOOK_PAUSE);
    }
    read()
}

pub struct Machine<'a> {
    pub env: &'a Env,
    pub cwd: &'a str,
    pub dir: String,
    pub queue: String,
    game: Cell<Option<(i64, bool)>>,
}

impl<'a> Machine<'a> {
    pub fn new(env: &'a Env, cwd: &'a str) -> io::Result<Machine<'a>> {
        let dir = slot_dir(env);
        let queue = queue_dir(&dir);
        std::fs::create_dir_all(&queue)?;
        Ok(Machine { env, cwd, dir, queue, game: Cell::new(None) })
    }

    pub fn place(&self) -> Place<'a> {
        Place { cwd: self.cwd, env: self.env }
    }

    pub fn config_file(&self) -> String {
        budget_config_path(self.env)
    }

    fn game(&self, patterns: &[String], now_ms: i64) -> bool {
        if let Some((_, game)) = self.game.get().filter(|(at, _)| now_ms - at < GAME_READ_MS) {
            return game;
        }
        let game = game_running(patterns, &process_table::rows().unwrap_or_default(), self.env);
        self.game.set(Some((now_ms, game)));
        game
    }

    pub fn limits(&self) -> Limits {
        let cfg = read_budget_config(&self.config_file());
        limits(self.env, &cfg, self.game(&cfg.game_processes, now_ms()))
    }

    pub fn width(&self) -> Width {
        width_mode(self.env, &read_budget_config(&self.config_file()))
    }

    pub fn holds(&self) -> io::Result<Vec<Value>> {
        live_holds(&self.dir, now_ms())
    }

    /// The cores no hold is charged for.
    pub fn free_cores(&self) -> i64 {
        let limits = self.limits();
        let holds = self.holds().unwrap_or_default();
        let room = Room { budget: limits.budget, holds: &holds, commit_free: f64::INFINITY, now_ms: now_ms() };
        (limits.budget - room.taken()).max(0)
    }

    pub fn look(&self) -> io::Result<Seen> {
        patiently(|| self.look_once())
    }

    fn look_once(&self) -> io::Result<Seen> {
        let now_ms = now_ms();
        let tickets = live_tickets(&self.queue, now_ms)?;
        let holds = self.holds()?;
        let commit_free = if holds.is_empty() { None } else { commit_free_bytes(self.env) };
        let mut parked = Vec::new();
        let mut quiet = Vec::new();
        for ticket in &tickets {
            let name = || text(ticket, "name").to_string();
            if parked_on(ticket, now_ms, self.place())? {
                parked.push(name());
            } else if let Some(until) = ticket.get(QUIET_UNTIL).and_then(Value::as_i64).filter(|until| *until > now_ms) {
                quiet.push((name(), until));
            }
        }
        Ok(Seen { now_ms, limits: self.limits(), width: self.width(), holds, tickets, commit_free: commit_free.unwrap_or(f64::INFINITY), parked, quiet })
    }
}

/// One reading of the queue.
pub struct Seen {
    pub now_ms: i64,
    pub limits: Limits,
    pub width: Width,
    pub holds: Vec<Value>,
    /// In the order they take cores in.
    pub tickets: Vec<Value>,
    pub commit_free: f64,
    /// The names of the tickets that wait for another writer's edit to land.
    pub parked: Vec<String>,
    /// The tickets in their quiet time after such an edit, each with when that ends.
    pub quiet: Vec<(String, i64)>,
}

impl Seen {
    pub fn room(&self) -> Room<'_> {
        Room { budget: self.limits.budget, holds: &self.holds, commit_free: self.commit_free, now_ms: self.now_ms }
    }

    pub fn grant(&self, ticket: &Value) -> i64 {
        self.room().grant(Ask::of(ticket, self.limits.budget))
    }

    /// The cores a member of a round takes on its turn; the round's own record costs it none.
    pub fn grant_on_turn(&self, ticket: &Value) -> i64 {
        let holds: Vec<Value> = self.holds.iter().filter(|hold| !is_round(hold)).cloned().collect();
        Room { holds: &holds, ..self.room() }.grant(Ask::of(ticket, self.limits.budget))
    }

    fn quiet_end(&self, name: &str) -> Option<i64> {
        self.quiet.iter().find(|(one, _)| one == name).map(|(_, until)| *until)
    }

    /// Whether the queue goes on without `ticket`: it waits for an edit, or in the quiet time after one.
    fn is_parked(&self, ticket: &Value) -> bool {
        self.parked.iter().any(|name| name == text(ticket, "name")) || self.quiet_end(text(ticket, "name")).is_some()
    }

    /// Whether a round that opens now leaves `name` out: an edit holds it back, or its quiet time has a while to run. Builds
    /// that waited for one edit end theirs within a poll of each other and share.
    pub fn is_kept_from_round(&self, name: &str) -> bool {
        self.parked.iter().any(|one| one == name) || self.quiet_end(name).is_some_and(|until| until > self.now_ms + QUIET_ENDS_TOGETHER_MS)
    }

    /// The hold whose folder lock `ticket` waits for.
    pub fn lock_of(&self, ticket: &Value) -> Option<&Value> {
        lock_holder(ticket, &self.holds, self.width)
    }

    /// Whether an earlier ticket of its folder goes before `own`. A parked one does not count, `own` itself does.
    pub fn is_behind(&self, ticket: &Value, own: &str) -> bool {
        let line: Vec<&Value> = self.tickets.iter().filter(|t| text(t, "name") == own || !self.is_parked(t)).collect();
        behind_same_folder(&line, ticket, self.width)
    }

    /// Whether `ticket` waits for something else than cores, so it holds up nobody.
    pub fn is_idle(&self, ticket: &Value, own: &str) -> bool {
        let is_parked = text(ticket, "name") != own && self.is_parked(ticket);
        is_parked || self.lock_of(ticket).is_some() || blocking_round(&self.holds, ticket).is_some() || self.is_behind(ticket, own)
    }

    /// One line on the first hold, with its line end; empty when there is none.
    pub fn holder_line(&self) -> String {
        self.holds.first().map_or_else(String::new, |hold| format!("{}\n", describe_holder(hold, self.limits.budget, self.now_ms)))
    }

    pub fn readout(&self) -> String {
        let line: Vec<&Value> = self.tickets.iter().collect();
        let reason = |ticket: &Value| match blocking_round(&self.holds, ticket) {
            Some(round) => format!("the shared build held by pid {} ({})", round["pid"], text(round, "label")),
            None if self.quiet_end(text(ticket, "name")).is_some() => "the quiet time after an edit it waited for (it holds nobody up)".to_string(),
            None => wait_reason(ticket, &line, self.is_parked(ticket), self.room(), self.width),
        };
        let waiting: Vec<(Value, String)> = self.tickets.iter().map(|ticket| (ticket.clone(), reason(ticket))).collect();
        format_snapshot(&self.limits, self.room(), &waiting)
    }
}
