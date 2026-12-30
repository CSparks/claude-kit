//! `builds --wait <file>` blocks once until no build compiles the file, or until its cap. While it waits, a build that asks
//! later sees the writer's window on the file and goes after it; one that asked before and can start goes first.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_broker::builds::batch_refusal::close_batch_refusals;
use kit_broker::flags::Flags;
use kit_broker::slots::build_write_hold::{compiling_holds, describe_hold, hold_starter, HoldContext};
use kit_broker::slots::cargo_scope_dirs::held_crates;
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_broker::slots::write_window::{kind, open_window, Place, FREE_WINDOW_S, REFUSED_WINDOW_S};
use kit_build::machine::Machine;
use kit_store::command::{Answer, Call, MISUSED};
use serde_json::Value;

use crate::now_ms;
use crate::run::wait_window;
use crate::writer::{named, unknown};

const FLAG: &str = "--wait";
const LOOK_EVERY_MS: f64 = 1000.0;
const MS_PER_SECOND: i64 = 1000;

/// A build that kept the file, as last seen.
struct Seen {
    name: String,
    line: String,
    held_s: i64,
    crates: Vec<String>,
}

struct Waited {
    is_free: bool,
    seen: Vec<Seen>,
    waited_s: u64,
}

struct Wait<'a> {
    call: &'a Call,
    machine: Machine<'a>,
    file: &'a str,
    writer: &'a str,
}

impl Wait<'_> {
    fn place(&self) -> Place<'_> {
        Place { cwd: &self.call.cwd, env: &self.call.env }
    }

    fn compiling(&self, builds: &[Value], now_ms: i64) -> io::Result<Vec<Value>> {
        let at = HoldContext { cwd: &self.call.cwd, env: &self.call.env, kit_root: &self.call.kit_root, now_ms, unreachable: &is_unreachable_source };
        compiling_holds(self.file, Some(builds), at)
    }

    /// The build of another writer that asked before `begun`, compiles the file and can start at its next look.
    fn starts_first(&self, begun: f64, now_ms: i64) -> io::Result<Option<Value>> {
        let seen = self.machine.look()?;
        let asked: Vec<Value> = seen.tickets.iter().filter(|ticket| text(ticket, "writer") != self.writer && date_parse(text(ticket, "ts")).is_some_and(|at| (at as f64) < begun)).cloned().collect();
        Ok(self.compiling(&asked, now_ms)?.into_iter().find(|ticket| !seen.is_idle(ticket, "") && seen.grant(ticket) > 0))
    }

    fn until_free(&self, cap: Duration, pause: Duration) -> io::Result<Waited> {
        let began = Instant::now();
        let mut kept: Vec<Seen> = Vec::new();
        let mut note = |build: &Value, line: String, held_s: i64| {
            let name = text(build, "name").to_string();
            let seen = Seen { line, held_s, crates: held_crates(build.get("scopeVia")), name };
            match kept.iter_mut().find(|known| known.name == seen.name) {
                Some(known) => *known = seen,
                None => kept.push(seen),
            }
        };
        let is_free = loop {
            let now = now_ms();
            // The window opens before the holds are read, so a build that asks later sees it.
            let window = open_window(self.file, self.writer, REFUSED_WINDOW_S, kind::REFUSED, now, self.place())?;
            let mut compiling = self.compiling(&self.machine.holds()?, now)?;
            let first = if compiling.is_empty() { self.starts_first(window.get("begun").and_then(Value::as_f64).unwrap_or(now as f64), now)? } else { None };
            // Reading the queue and the free memory takes a while under load; a build may have started meanwhile.
            if compiling.is_empty() && first.is_none() {
                compiling = self.compiling(&self.machine.holds()?, now)?;
            }
            for hold in &compiling {
                let held_s = date_parse(text(hold, "ts")).map_or(0, |since| ((now - since + MS_PER_SECOND / 2) / MS_PER_SECOND).max(0));
                note(hold, format!("{}; started by {}", describe_hold(hold, now), hold_starter(hold)), held_s);
            }
            if let Some(ticket) = &first {
                note(ticket, format!("a build queued before this wait, which starts first: {}; started by {}", text(ticket, "label"), hold_starter(ticket)), 0);
            }
            if compiling.is_empty() && first.is_none() {
                break true;
            }
            if began.elapsed() >= cap {
                break false;
            }
            thread::sleep(pause);
        };
        Ok(Waited { is_free, seen: kept, waited_s: began.elapsed().as_secs_f64().round() as u64 })
    }

    fn answer(&self, waited: &Waited) -> io::Result<Answer> {
        let Waited { is_free, seen, waited_s } = waited;
        // At the cap the writer keeps its place before builds that ask later while it sends its next wait or edit.
        open_window(self.file, self.writer, FREE_WINDOW_S, if *is_free { kind::FREE } else { kind::REFUSED }, now_ms(), self.place())?;
        if *is_free {
            close_batch_refusals(self.writer, &self.call.env).map_err(io::Error::other)?;
        }
        let (file, promise) = (self.file, promise());
        let code = if *is_free { 0 } else { MISUSED };
        if seen.is_empty() {
            return Ok(Answer { stdout: format!("builds --wait: no build is compiling {file}; the edit passes now. {promise}\n"), stderr: String::new(), code });
        }
        let verb = if *is_free { "stopped compiling after" } else { "still compiling after" };
        let mut lines: Vec<String> = seen.iter().map(|build| format!("builds --wait: {verb} {}s: {}", build.held_s, build.line)).collect();
        let mut crates: Vec<&str> = seen.iter().filter(|_| !is_free).flat_map(|build| build.crates.iter().map(String::as_str)).collect();
        crates.sort_unstable();
        crates.dedup();
        if !crates.is_empty() {
            lines.push(format!("builds --wait: crates that build compiles: {}. Send no edit into any of them before a wait says free: a batch would land partly.", crates.join(", ")));
        }
        lines.push(if *is_free {
            format!("builds --wait: {file} is free after waiting {waited_s}s; send the whole batch now. {promise}")
        } else {
            format!("builds --wait: still compiling after waiting {waited_s}s (cap reached): hand off or work elsewhere (exit {MISUSED})")
        });
        Ok(Answer { stdout: format!("{}\n", lines.join("\n")), stderr: String::new(), code })
    }
}

fn promise() -> String {
    format!("For {FREE_WINDOW_S}s no other writer's build of this crate, or of a crate that depends on it, that asks from now on starts before this edit lands. A build that asked before this edit began may start at any time, and each later edit of the batch holds only the builds that ask once it is on its way, so send the whole batch in one message (KIT-D236).")
}

pub fn answer(call: &Call, flags: &Flags) -> Answer {
    let refused = |why: &str| Answer { stdout: String::new(), stderr: format!("{why}\n"), code: MISUSED };
    let Some(file) = flags.value("wait") else {
        return refused("builds --wait: a file path is required (builds --wait <file> [--timeout <s>] [--tool-timeout <s>])");
    };
    let writer = match flags.value("writer").map_or_else(|| named(FLAG, file, &call.env), |writer| Ok(writer.to_string())) {
        Ok(writer) => writer,
        Err(why) => return refused(&why),
    };
    if let Some(why) = unknown(&writer, &call.env) {
        return refused(&why);
    }
    let pause = Duration::from_secs_f64(flags.number("poll").unwrap_or(LOOK_EVERY_MS).max(1.0) / MS_PER_SECOND as f64);
    let waited = Machine::new(&call.env, &call.cwd).and_then(|machine| {
        let wait = Wait { call, machine, file, writer: &writer };
        let waited = wait.until_free(Duration::from_secs_f64(wait_window(flags)), pause)?;
        wait.answer(&waited)
    });
    waited.unwrap_or_else(|why| refused(&format!("builds --wait: the build records cannot be read: {why}")))
}
