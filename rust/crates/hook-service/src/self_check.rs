//! What a service proves of itself before it takes the lease from another: it answers on its port, every event reaches its
//! hooks, and the database opens.

use std::fs;
use std::thread;
use std::time::Duration;

use hook_core::Event;
use kit_base::jspath::{self, Style};
use kit_base::{Clock, Env};
use kit_store::cache;
use kit_store::questions::reap_state::reap_stamp_path;
use serde_json::{json, Value};

use crate::http::{self, TOKEN_HEADER};
use crate::lease::Lease;
use crate::proof::{self, NONCE_HEADER};

const SESSION: &str = "hook-service-check";
/// Above the longest limit of a hook on these events; the starter's own limit is shorter.
const EVENT_WAIT: Duration = Duration::from_secs(120);
const JUDGED: u16 = 200;
/// An event with a hook that has no port: the client has the program answer it elsewhere, as before the swap.
const UNPORTED: u16 = 409;
/// The database is closed for a moment while the other service refreshes it.
const DATABASE_TRIES: usize = 20;
const DATABASE_PAUSE: Duration = Duration::from_millis(250);

/// One call of each kind the kit has hooks for.
fn calls(dir: &str) -> [(&'static str, Value); 4] {
    [
        ("Bash", json!({ "command": "git status" })),
        ("Edit", json!({ "file_path": jspath::join(Style::native(), &[dir, "a.rs"]), "old_string": "one", "new_string": "two" })),
        ("Workflow", json!({ "script": "return 1;" })),
        ("Read", json!({ "file_path": jspath::join(Style::native(), &[dir, "a.rs"]) })),
    ]
}

fn payloads(dir: &str) -> Vec<(Event, Value)> {
    let of = |event: Event, more: Value| {
        let mut payload = json!({ "hook_event_name": event.name(), "session_id": SESSION, "cwd": dir });
        more.as_object().into_iter().flatten().for_each(|(name, value)| payload[name] = value.clone());
        (event, payload)
    };
    let mut found = Vec::new();
    for event in Event::ALL {
        match event {
            Event::PreToolUse | Event::PostToolUse | Event::PostToolUseFailure => {
                found.extend(calls(dir).map(|(tool, input)| of(event, json!({ "tool_name": tool, "tool_input": input, "tool_use_id": "check" }))));
            }
            Event::SessionStart => found.push(of(event, json!({ "source": "startup" }))),
            Event::UserPromptSubmit => found.push(of(event, json!({ "prompt": "Does the build pass?" }))),
            _ => found.push(of(event, json!({ "agent_id": "check", "agent_type": "Explore" }))),
        }
    }
    found
}

/// The environment of the check's session: every folder a hook writes to lies in `dir`, and nothing lasting is written.
fn session(dir: &str) -> Value {
    let at = |name: &str| jspath::join(Style::native(), &[dir, name]);
    json!({
        "HOME": at("home"), "USERPROFILE": at("home"), "CLAUDE_HOME": at("home"), "TEMP": at("temp"), "TMP": at("temp"), "TMPDIR": at("temp"),
        "CLAUDE_KIT_GATE_DRY_RUN": "1", "CLAUDE_KIT_PIN_FETCH": "0", "CLAUDE_KIT_REGISTRY": at("registry.json"), "CLAUDE_KIT_DB": at("none.db"),
        "CLAUDE_KIT_TURN_STATE": at("state"), "CLAUDE_KIT_REAP_STAMP_DIR": at("reap"), "CLAUDE_KIT_BUILD_SLOT_DIR": at("slots"),
    })
}

/// The check of a service looks after no process of the machine: its session has swept them just now.
fn leave_processes_alone(session: &Value) -> Result<(), String> {
    let pairs: Vec<(&str, &str)> = session.as_object().into_iter().flatten().filter_map(|(name, value)| Some((name.as_str(), value.as_str()?))).collect();
    let stamp = reap_stamp_path(&Env::from_pairs(pairs)).map_err(|error| error.to_string())?;
    fs::write(stamp, Clock::system().now_ms.to_string()).map_err(|error| error.to_string())
}

fn answers(lease: &Lease, event: Event, body: &str) -> Result<(), String> {
    let failed = |why: String| format!("it did not answer {event}: {why}");
    let nonce = proof::random().map_err(|error| failed(error.to_string()))?;
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let (status, text) = http::send(lease.port, "POST", &format!("/event/{event}"), &headers, body, EVENT_WAIT).map_err(|error| failed(error.to_string()))?;
    match status {
        JUDGED | UNPORTED if proof::open(&lease.token, &nonce, &text).is_some() => Ok(()),
        _ => Err(failed(format!("status {status}"))),
    }
}

fn opens_the_database(env: &Env) -> Result<(), String> {
    let mut tries = 0;
    loop {
        // A machine whose database is not there yet has it filled by the service.
        if !fs::exists(cache::db_path(env)).unwrap_or(true) {
            return Ok(());
        }
        let Err(why) = cache::warm(env) else { return Ok(()) };
        tries += 1;
        if tries >= DATABASE_TRIES {
            return Err(why.to_string());
        }
        thread::sleep(DATABASE_PAUSE);
    }
}

/// Asks the service of `lease`, which nobody else knows yet. `dir` is a folder of the check's own and is removed.
pub fn check(lease: &Lease, dir: &str, env: &Env) -> Result<(), String> {
    for name in ["home", "temp"] {
        fs::create_dir_all(jspath::join(Style::native(), &[dir, name])).map_err(|error| error.to_string())?;
    }
    let session = session(dir);
    leave_processes_alone(&session)?;
    let one = |(event, payload): (Event, Value)| answers(lease, event, &json!({ "payload": payload, "env": session, "cwd": dir }).to_string());
    let done = opens_the_database(env).and_then(|()| payloads(dir).into_iter().try_for_each(one));
    let _ = fs::remove_dir_all(dir);
    done
}
