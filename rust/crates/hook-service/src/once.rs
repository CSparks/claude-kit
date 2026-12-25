//! One event answered by a program of its own, for a client that reached no service: the same hooks, no JavaScript and no
//! second program. Each one is kept in a file, so that many of them are an excess like any other.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::time::{Duration, Instant, SystemTime};

use hook_core::budget::EXCESS;
use hook_core::outcome::file_tickets;
use hook_core::runs::Did;
use hook_core::{Budget, Call, Event, Payload, Run, Runner};
use kit_background_facts::line;
use kit_base::{jstext, stdin, Clock, Env};
use kit_store::frameworks::block_once::first_sighting;
use serde_json::{json, Value};

use crate::event::{self, Host};
use crate::excess::{Caller, Excesses, Seen};
use crate::files::lines_of;
use crate::hooks::ported;
use crate::lease::Place;
use crate::meter::Meter;
use crate::starts::begin;

/// The row of these programs in the times.
const ROW: &str = "(no hook service)";
/// The service answers every event, so one program is already one too many.
const BUDGET: Budget = Budget { ms: u32::MAX, starts: 0 };
const MOST_BYTES: u64 = 1024 * 1024;
const JUDGED: u16 = 200;
const UNKEPT: &str = "none runs, so the work-item database is not brought level with files changed by hand or by git: checks judge by the tickets and decisions of its last refresh. `q`, `t` and `cap` refresh it.";

fn run() -> Run {
    Run { hook: ROW, ms: 0.0, starts: 1, budget: BUDGET, did: Did::Nothing }
}

struct Fallback {
    at_ms: i64,
    event: Event,
    caller: Caller,
}

impl Fallback {
    fn line(&self, why: &str) -> String {
        let Caller { session, agent, tool } = &self.caller;
        jstext::to_json(&json!({ "at": self.at_ms, "event": self.event.name(), "session": session, "agent": agent, "tool": tool, "why": why }))
    }

    fn read(line: &str) -> Option<Fallback> {
        let line: Value = serde_json::from_str(line).ok()?;
        let text = |key: &str| line[key].as_str().unwrap_or("").to_string();
        let caller = Caller { session: text("session"), agent: text("agent"), tool: text("tool") };
        Some(Fallback { at_ms: line["at"].as_i64()?, event: Event::parse(&text("event"))?, caller })
    }
}

fn append(file: &str, line: &str) -> io::Result<()> {
    if fs::metadata(file).is_ok_and(|meta| meta.len() >= MOST_BYTES) {
        fs::rename(file, format!("{file}.1"))?;
    }
    OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("{line}\n").as_bytes())
}

/// The ticket of an excess the late lines of `file` hold.
fn excess_in(file: &str, now_ms: i64) -> Option<Value> {
    let mut late = VecDeque::new();
    for line in lines_of(file) {
        late.extend(Fallback::read(&line).filter(|one| one.at_ms >= now_ms - EXCESS.window_ms));
    }
    let mut excesses = Excesses::default();
    let mut filings = late.into_iter().zip(0..).flat_map(|(one, call_key)| excesses.see(&Seen { at_ms: one.at_ms, event: one.event, caller: one.caller, call_key, runs: &[run()] }));
    let mut ticket = filings.next()?.ticket;
    let detail = format!("The hook service does not answer: each of these events started a program of its own. Why it did not is in {file}, line by line.\n\n{}", ticket["detail"].as_str().unwrap_or(""));
    ticket["title"] = Value::from("the hook service does not answer: events start a program each");
    ticket["detail"] = Value::from(detail);
    Some(ticket)
}

/// True for the one program that files it, until the review of an excess is over.
fn is_first(claim: &str) -> bool {
    let is_old = |meta: fs::Metadata| {
        let age = meta.modified().ok().and_then(|made| SystemTime::now().duration_since(made).ok());
        age.is_some_and(|age| age >= Duration::from_millis(EXCESS.reviewed_ms.unsigned_abs()))
    };
    if fs::metadata(claim).is_ok_and(is_old) {
        let _ = fs::remove_file(claim);
    }
    OpenOptions::new().write(true).create_new(true).open(claim).is_ok()
}

fn call_of(payload: Payload, request: &Value, root: &str, env: &Env) -> Call {
    let cwd = request["cwd"].as_str().unwrap_or("").to_string();
    Call { payload, env: env.clone(), clock: Clock::system(), cwd, command_dir: String::new(), kit_root: root.to_string(), deadline: Instant::now() }
}

/// Keeps that the event had no service. The answer is out by now; one program of many files the ticket.
fn count(call: &Call, why: &str, place: &Place, host: &Host) {
    let caller = Caller { session: call.payload.session_id().to_string(), agent: call.agent(), tool: call.payload.tool_name().to_string() };
    let one = Fallback { at_ms: call.clock.now_ms, event: call.event(), caller };
    host.meter.times.add(one.at_ms, one.event, &one.caller, &[run()]);
    host.meter.times.flush();
    let file = place.fallbacks();
    let _ = append(&file, &one.line(why));
    if place.is_off() {
        return;
    }
    let claim = format!("{file}.filed");
    if let Some(ticket) = excess_in(&file, one.at_ms).filter(|_| is_first(&claim)) {
        // One that could not be filed is left to the next program.
        if file_tickets(call, &[ticket]).iter().all(String::is_empty) {
            let _ = fs::remove_file(&claim);
        }
    }
}

/// Reads `{ payload, env, cwd, why, start }` from standard input and prints `{ status, stdout, stderr, notice? }`. With `start` it
/// also starts a service in the background; `notice` says why it did not. An error means nothing judged the event.
pub fn answer(root: &str, env: &Env) -> io::Result<()> {
    let mut body = Vec::new();
    io::stdin().read_to_end(&mut body)?;
    let body = String::from_utf8_lossy(&body);
    let request = stdin::parse_payload(&body).map_err(|error| io::Error::other(error.to_string()))?;
    line::close();
    let place = Place::of(env);
    // Nothing the folder is needed for may keep the event from being judged.
    let aside = place.create().unwrap_or_default();
    let started = if request["start"] == true && !place.is_off() {
        std::env::current_exe().and_then(|program| begin(&place, &program.to_string_lossy(), root, &[], env)).map(drop)
    } else {
        Ok(())
    };
    // Its failures are not filed: a service that runs files them, and this process ends with the answer.
    let meter = Meter::filing_with(place.times(), |_, _| Vec::new());
    let host = Host { runner: Runner::new(ported()), machine: env.clone(), kit_root: root.to_string(), meter };
    let payload = Payload::from_value(request["payload"].clone()).map_err(|error| io::Error::other(error.to_string()))?;
    let mut reply = event::answer(&host, payload.event().name(), &body);
    if reply.status != JUDGED {
        return Err(io::Error::other(format!("no hook judged the event: {}", reply.body)));
    }
    let failed = started.err().map(|why| format!("hook service: it did not start: {why}. Until one runs, a program of its own judges each event."));
    let moved = (!aside.is_empty()).then(|| format!("hook service: something else stood in the place of its files and was renamed: {}.", aside.join(", ")));
    // The database is kept level by the service alone; one that is starting will do it.
    let behind = (place.is_off() || failed.is_some()) && first_sighting(&format!("no-service-{}", payload.session_id()), UNKEPT, env);
    let behind = behind.then(|| format!("hook service: {UNKEPT}"));
    let notices: Vec<String> = [failed, moved, behind].into_iter().flatten().collect();
    if !notices.is_empty() {
        reply.body["notice"] = Value::from(notices.join("\n"));
    }
    let mut out = io::stdout();
    out.write_all(jstext::to_json(&reply.body).as_bytes())?;
    out.flush()?;
    count(&call_of(payload, &request, root, env), request["why"].as_str().unwrap_or(""), &place, &host);
    Ok(())
}
