//! What the wiring of the door still starts a program for. Claude Code sends no SessionStart by `http`, and only a program can
//! start the door. Both lines also record which Claude Code started them, the only program the door takes events of:
//!
//! ```text
//! kit-hook door SessionStart <part>/<of>   judges the start of a session as `kit-hook claude` does; the first part also keeps
//!                                          the session's environment for the door and starts the door
//! kit-hook door wake                       once for each prompt: starts the door unless it answers, and refuses the prompt while
//!                                          another program has its port
//! ```

use std::thread;

use hook_core::Event;
use kit_base::Env;
use serde_json::{json, Value};

use super::keep::{ensure, Shut};
use super::peer::record_parent;
use super::port_of;
use crate::claude::{self, Part, Printed};
use crate::client::own_root;
use crate::lease::Place;
use crate::sessions;

fn started(env: &Env) -> Result<(), Shut> {
    let place = Place::of(env);
    let recorded = record_parent(&place);
    let root = own_root().ok_or_else(|| Shut::at(&place, port_of(env), "the kit folder of the program is gone".into()))?;
    ensure(&place, &root, env)?;
    recorded.map_err(Shut::Failed)
}

fn told(shut: &Shut) -> String {
    match shut {
        Shut::Taken(why) => format!("hook service: {why}. It could let every tool call pass unchecked, so no prompt is taken until that program has ended."),
        Shut::Failed(why) => format!("hook service: its door takes no call of this session, so every tool call is refused until it does: {why}. The next prompt tries again."),
    }
}

/// Says in `printed` why no call of this session can pass. The agent hears it from each refusal.
fn unreachable(printed: &mut Printed, shut: &Shut) {
    let mut document: Value = serde_json::from_str(&printed.stdout).unwrap_or_else(|_| json!({}));
    let said = document["systemMessage"].as_str().map(|said| format!("{said}\n")).unwrap_or_default();
    document["systemMessage"] = format!("{said}{}", told(shut)).into();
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
        (claude::answer(Event::SessionStart, part, raw, env), door.join().unwrap_or_else(|_| Err(Shut::Failed("its start failed".into()))))
    });
    if let Err(shut) = started {
        unreachable(&mut printed, &shut);
    }
    if let Err(error) = kept {
        printed.stderr.push_str(&format!("\nhook service: the environment of this session could not be kept: {error}"));
    }
    printed
}

pub fn wake(env: &Env) -> Printed {
    let mut printed = Printed::default();
    match started(env) {
        Ok(()) => {}
        // A hook line cannot prove who answers it. This program can, so it refuses for the lines.
        Err(shut @ Shut::Taken(_)) => printed.stdout = json!({ "decision": "block", "reason": told(&shut) }).to_string(),
        Err(shut) => unreachable(&mut printed, &shut),
    }
    printed
}
