//! A client for a host that starts a program for every hook event and loads no module (`src/bin/kit-hook.rs`). It follows
//! `hooks/service-module/client.js`: a slow service is waited for, a dead one is started again by one event of the machine,
//! and an event that reaches none is judged by `hook-service --answer`.

use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use hook_core::Event;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use crate::http::{self, TOKEN_HEADER};
use crate::lease::{Lease, Place};
use crate::proof::{self, NONCE_HEADER};
use crate::start::program_of;

/// For all the services one event asks. With the program after them it stays below the ten minutes Codex gives a hook.
const MOST_WAIT: Duration = Duration::from_secs(300);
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
}

/// Why a service gave no answer. `Gone`: nobody serves there, so another one is looked for.
enum Missed {
    Gone(String),
    Slow(String),
}

fn ask_lease(lease: &Lease, event: &str, body: &str, until: Instant) -> Result<Value, Missed> {
    let nonce = proof::random().map_err(|error| Missed::Slow(error.to_string()))?;
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let left = until.saturating_duration_since(Instant::now()).max(LOOK_EVERY);
    let sent = http::send(lease.port, "POST", &format!("/event/{event}"), &headers, body, left);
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

/// The answer of a service, or why there is none and whether this event is to start one.
fn ask_services(place: &Place, event: &str, body: &str) -> Result<Value, (String, bool)> {
    let until = Instant::now() + MOST_WAIT;
    let mut why = "there is no service".to_string();
    for _ in 0..MOST_SERVICES {
        let known = place.read();
        // The port may be another program's by now: the token and the event go out once it has proved itself.
        if let Some(lease) = place.live() {
            match ask_lease(&lease, event, body, until) {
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
    let mut command = Command::new(program);
    command.args(["--root", asked.root, "--answer"]).env_clear().envs(asked.env.iter());
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(body.as_bytes())?;
    }
    let done = child.wait_with_output()?;
    if !done.status.success() {
        return Err(io::Error::other(format!("{} ({})", String::from_utf8_lossy(&done.stderr).trim(), done.status)));
    }
    Ok(serde_json::from_slice(&done.stdout)?)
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
        match ask_services(&asked.place, event, &jstext::to_json(&body)) {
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
