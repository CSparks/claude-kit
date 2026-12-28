//! One event request: reads it into a [`Call`], has the ported hooks answer it, and gives the HTTP reply.

use std::time::Instant;

use hook_core::outcome::REFUSED;
use hook_core::run::NotAnswered;
use hook_core::{Call, Event, Outcome, Payload, Runner};
use kit_base::jspath::{self, Style};
use kit_base::{stdin, Clock, Env};
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::shell_of_tool;
use serde_json::{json, Map, Value};

use crate::ahead::Ahead;
use crate::meter::Meter;
use crate::session_env::session_env;

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

impl Reply {
    pub fn new(status: u16, body: Value) -> Reply {
        Reply { status, body }
    }

    fn of(outcome: Outcome) -> Reply {
        Reply::new(200, json!({ "status": outcome.status, "stdout": outcome.stdout, "stderr": outcome.stderr }))
    }
}

/// What the service holds for every session: the ports, its own environment, the kit's folder and what the hooks cost.
pub struct Host {
    pub runner: Runner,
    pub machine: Env,
    pub kit_root: String,
    pub meter: Meter,
    pub ahead: Ahead,
}

/// The directory a shell command acts in, "" for any other call (`useCommandDirectory` of hooks/lib/stdin.mjs).
fn command_dir(payload: &Payload, cwd: &str, env: &Env) -> String {
    match stdin::shell_command(payload.value()) {
        Some(command) => command_cwd(command, cwd, None, shell_of_tool(payload.tool_name()), env),
        None => String::new(),
    }
}

fn read_call(host: &Host, event: Event, body: &str) -> Result<Call, String> {
    let mut request = stdin::parse_payload(body).map_err(|error| error.to_string())?;
    let payload = request.get_mut("payload").map(Value::take).unwrap_or_default();
    let payload = Payload::from_value(payload).map_err(|error| error.to_string())?;
    if payload.event() != event {
        return Err(format!("the request says {event} and its payload {}", payload.event()));
    }
    let cwd = request.get("cwd").and_then(Value::as_str).unwrap_or("").to_string();
    if !jspath::is_absolute(Style::native(), &cwd) {
        return Err("it names no working directory".to_string());
    }
    let none = Map::new();
    let env = session_env(&host.machine, request.get("env").and_then(Value::as_object).unwrap_or(&none));
    let command_dir = command_dir(&payload, &cwd, &env);
    Ok(Call { payload, env, clock: Clock::system(), cwd, command_dir, kit_root: host.kit_root.clone(), deadline: Instant::now() })
}

/// A gate refuses what could not be read; any other event goes on and the transcript keeps why nothing ran.
fn unread(event: Event, why: &str) -> Outcome {
    if !event.is_gate() {
        return Outcome { stderr: format!("hook service: this {event} event could not be read, so none of its hooks ran: {why}\n"), ..Outcome::default() };
    }
    let stderr = format!(
        "\nBLOCKED: the hook service could not read this {event} event, so no check judged it (check-id hook-input): {why}.\n\
         Try once more; if it repeats, report it to the coordinator.\n"
    );
    Outcome { status: REFUSED, stderr, ..Outcome::default() }
}

pub fn answer(host: &Host, event_name: &str, body: &str) -> Reply {
    let Some(event) = Event::parse(event_name) else {
        return Reply::new(404, json!({ "error": "no such event" }));
    };
    let call = match read_call(host, event, body) {
        Ok(call) => call,
        Err(why) => return Reply::of(unread(event, &why)),
    };
    let answered = host.runner.answer(&call);
    // After the event, so a reading it starts does not compete with its checks.
    host.ahead.saw(&call);
    match answered {
        Ok(answered) => Reply::of(host.meter.note(&call, answered)),
        Err(NotAnswered::Unported(hooks)) => Reply::new(409, json!({ "unported": hooks })),
        Err(NotAnswered::Broken) => Reply::new(500, json!({ "error": "the hook core failed" })),
    }
}
