//! What the wiring of the door still starts a program for. Claude Code sends no SessionStart by `http`, and only a program can
//! start the door:
//!
//! ```text
//! kit-hook door SessionStart <part>/<of>   judges the start of a session as `kit-hook claude` does; the first part also keeps
//!                                          the session's environment for the door and starts the door
//! kit-hook door wake                       starts the door unless it answers, once for each prompt
//! ```

use std::thread;

use hook_core::Event;
use kit_base::Env;
use serde_json::{json, Value};

use super::keep::ensure;
use crate::claude::{self, Part, Printed};
use crate::client::own_root;
use crate::lease::Place;
use crate::sessions;

fn started(env: &Env) -> Result<(), String> {
    let root = own_root().ok_or("the kit folder of the program is gone")?;
    ensure(&Place::of(env), &root, env).map_err(|error| error.to_string())
}

/// Says in `printed` that no call of this session can pass. The agent hears it from each refusal.
fn unreachable(printed: &mut Printed, why: &str) {
    let mut document: Value = serde_json::from_str(&printed.stdout).unwrap_or_else(|_| json!({}));
    let said = document["systemMessage"].as_str().map(|said| format!("{said}\n")).unwrap_or_default();
    document["systemMessage"] = format!("{said}hook service: its door does not answer, so every tool call is refused until it does: {why}. The next prompt tries again.").into();
    printed.stdout = document.to_string();
}

pub fn start(part: Part, raw: &str, env: &Env) -> Printed {
    if !part.is_first() {
        return claude::answer(Event::SessionStart, part, raw, env);
    }
    let payload: Value = serde_json::from_str(raw).unwrap_or_default();
    let kept = sessions::keep(&Place::of(env), payload["session_id"].as_str().unwrap_or(""), env);
    let (mut printed, started) = thread::scope(|scope| {
        let door = scope.spawn(|| started(env));
        (claude::answer(Event::SessionStart, part, raw, env), door.join().unwrap_or_else(|_| Err("its start failed".to_string())))
    });
    if let Err(why) = started {
        unreachable(&mut printed, &why);
    }
    if let Err(error) = kept {
        printed.stderr.push_str(&format!("\nhook service: the environment of this session could not be kept: {error}"));
    }
    printed
}

pub fn wake(env: &Env) -> Printed {
    let mut printed = Printed::default();
    if let Err(why) = started(env) {
        unreachable(&mut printed, &why);
    }
    printed
}
