//! Asks the service for one event, from the program a host starts for it (`src/bin/kit-hook.rs`). A slow service is waited for,
//! a dead one is started again by one event of the machine, and an event that reaches none is judged by `hook-service --answer`.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::Event;
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use crate::http::{self, CALL_HEADER, TOKEN_HEADER};
use crate::lease::{Lease, Place, DIR_ENV};
use crate::proof::{self, NONCE_HEADER};
use crate::server::{ENDED, EVENT};
use crate::start::program_of;

/// How long an event waits for a service that another one starts.
const START_WAIT: Duration = Duration::from_secs(7);
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Services one event may ask in turn: the one it knew, its successor and one more.
const MOST_SERVICES: usize = 3;
const OK: u16 = 200;
/// The service is ending: another one has its lease or is about to.
const LEAVING: u16 = 503;
const SWITCHED_OFF: &str = "hook service: switched off by its `off` file, so each event starts a program of its own. The checks still run, by the ticket database as it stands: without a service only `t`, `cap` and `q` refresh it.";

pub struct Asked<'a> {
    pub place: Place,
    /// The kit folder whose program judges when no service does.
    pub root: &'a str,
    pub env: &'a Env,
    /// Until when there is to be an answer, whoever gives it. The services have half of what is left, so that the program
    /// after them has as much.
    pub until: Instant,
}

/// Why a service gave no answer. `Gone`: nobody serves there, so another one is looked for.
enum Missed {
    Gone(String),
    Slow(String),
}

/// One event as a service is asked for it.
struct Question<'a> {
    event: &'a str,
    /// The id of its tool call, empty for an event of none.
    call: &'a str,
    body: &'a str,
}

fn ask_lease(lease: &Lease, way: &str, question: &Question, until: Instant) -> Result<Value, Missed> {
    let nonce = proof::random().map_err(|error| Missed::Slow(error.to_string()))?;
    let mut headers = vec![(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    if !question.call.is_empty() {
        headers.push((CALL_HEADER, question.call));
    }
    let left = until.saturating_duration_since(Instant::now()).max(LOOK_EVERY);
    let sent = http::send(lease.port, "POST", &format!("{way}{}", question.event), &headers, question.body, left);
    let (status, text) = sent.map_err(|error| match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Missed::Slow("the hook service took too long".to_string()),
        _ => Missed::Gone(format!("no answer: {error}")),
    })?;
    match status {
        OK => {
            let answer = proof::open(&lease.token, &nonce, &text).filter(|answer| answer["status"].is_i64());
            answer.ok_or_else(|| Missed::Slow("the hook service gave no status".to_string()))
        }
        LEAVING => Err(Missed::Gone("the hook service is leaving".to_string())),
        _ => Err(Missed::Slow(format!("the hook service answered {status}"))),
    }
}

/// Another lease than the one of `failed`, as soon as there is one; `Err(true)` when this event is to start the service.
fn successor(place: &Place, failed: Option<&Lease>) -> Result<(), bool> {
    let is_there = || place.read().is_some_and(|lease| failed.is_none_or(|failed| failed.token != lease.token));
    let started = Instant::now();
    loop {
        if is_there() {
            return Ok(());
        }
        match place.claim_start() {
            Ok(()) if is_there() => {
                place.leave_start();
                return Ok(());
            }
            Ok(()) => return Err(true),
            Err(age) if age > START_WAIT || started.elapsed() >= START_WAIT => return Err(false),
            Err(_) => thread::sleep(LOOK_EVERY),
        }
    }
}

/// The answer of the service that judged the start of a call, when another one has its lease by now: only that one can compare
/// the end with it.
fn ask_earlier(place: &Place, question: &Question, until: Instant) -> Option<Value> {
    if question.call.is_empty() || !question.event.starts_with(Event::PostToolUse.name()) {
        return None;
    }
    place.earlier().iter().filter(|lease| lease.answers()).find_map(|lease| ask_lease(lease, ENDED, question, until).ok())
}

/// The answer of a service, or why there is none and whether this event is to start one.
fn ask_services(asked: &Asked, question: &Question) -> Result<Value, (String, bool)> {
    let place = &asked.place;
    let until = Instant::now() + asked.until.saturating_duration_since(Instant::now()) / 2;
    if let Some(answer) = ask_earlier(place, question, until) {
        return Ok(answer);
    }
    let mut why = "there is no service".to_string();
    for _ in 0..MOST_SERVICES {
        let known = place.read();
        // The port may be another program's by now: the token and the event go out once it has proved itself.
        if let Some(lease) = place.live() {
            match ask_lease(&lease, EVENT, question, until) {
                Ok(answer) => return Ok(answer),
                Err(Missed::Slow(slow)) => return Err((slow, false)),
                Err(Missed::Gone(gone)) => why = gone,
            }
        } else if known.is_some() {
            why = "the service of the lease does not answer".to_string();
        }
        successor(place, known.as_ref()).map_err(|start| (why.clone(), start))?;
    }
    Err((why, false))
}

fn ask_program(asked: &Asked, body: &str) -> io::Result<Value> {
    let program = program_of(asked.root).ok_or_else(|| io::Error::other(format!("{} holds no hook service", asked.root)))?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let cwd = cwd.to_str().filter(|cwd| !cwd.is_empty()).unwrap_or(asked.root);
    let args = ["--root", asked.root, "--answer"];
    let mut env = asked.env.ending_by(asked.until);
    env.set(DIR_ENV, asked.place.dir());
    let ran = run_program(&Program { program: &program, args: &args, cwd, env: &env, stdin: Some(body.as_bytes()), limit_ms: None });
    match ran.ending {
        Ending::Exited(Some(0)) => Ok(serde_json::from_slice(&ran.stdout)?),
        Ending::Exited(code) => Err(io::Error::other(format!("{} (exit code {code:?})", String::from_utf8_lossy(&ran.stderr).trim()))),
        Ending::TimedOut => Err(io::Error::new(io::ErrorKind::TimedOut, "the program that judges when there is no hook service took too long and was ended")),
        Ending::NotStarted(kind) => Err(kind.into()),
    }
}

/// The kit folder of the running program, spelled as the service spells its own.
pub fn own_root() -> Option<String> {
    let program = std::env::current_exe().ok()?;
    let bin = jspath::dirname(Style::native(), program.to_str()?);
    jspath::realpath(&jspath::dirname(Style::native(), &bin))
}

/// What the hooks of one event ended with: `{ status, stdout, stderr, notice? }`. An error means nothing judged it.
pub fn ask(asked: &Asked, event: &str, payload: &Value, cwd: &str) -> io::Result<Value> {
    let env: serde_json::Map<String, Value> = asked.env.iter().map(|(name, value)| (name.to_string(), Value::from(value))).collect();
    let mut body = json!({ "payload": payload, "env": env, "cwd": cwd });
    let is_off = asked.place.is_off();
    let (why, start) = if is_off {
        ("it is switched off".to_string(), false)
    } else {
        // A header holds no other id; without one the call is judged all the same.
        let call = payload["tool_use_id"].as_str().filter(|id| id.bytes().all(|byte| byte.is_ascii_graphic())).unwrap_or("");
        match ask_services(asked, &Question { event, call, body: &jstext::to_json(&body) }) {
            Ok(mut answer) => {
                if let Some(notice) = asked.place.notice() {
                    answer["notice"] = Value::from(notice);
                }
                return Ok(answer);
            }
            Err(missed) => missed,
        }
    };
    body["why"] = Value::from(why);
    body["start"] = Value::from(start);
    let mut answer = ask_program(asked, &jstext::to_json(&body))?;
    // Once a session: this program keeps nothing from one event to the next.
    if is_off && event == Event::SessionStart.name() {
        let said = [answer["notice"].as_str(), Some(SWITCHED_OFF)].into_iter().flatten().collect::<Vec<_>>().join("\n");
        answer["notice"] = Value::from(said);
    }
    Ok(answer)
}
