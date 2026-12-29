//! One hook event of Codex: its payload as the hooks read Claude Code's, and what they say as Codex reads it.
//!
//! The events and most fields are the same. Codex names a shell call `Bash` whatever the shell is, and runs the hook lines in the
//! shell it runs the calls in; a file edit is an `apply_patch` ([`patch`]). Its `spawn_agent` is passed: the dispatch rules name
//! Claude's models. It has no event for a failed call.

mod patch;
mod reply;

use std::time::{Duration, Instant};

use hook_core::{wiring, Event};
use kit_base::{stdin, Env};
use serde_json::{json, Value};

use crate::client::{ask, own_root, Asked};
use crate::lease::Place;
use crate::said::Said;
use reply::reply;

pub const PATCH: &str = "apply_patch";
/// For all the calls of one event together. Codex ends a hook after ten minutes; this program is to have refused by then.
const LIMIT: Duration = Duration::from_secs(9 * 60);
/// Sets it in ms, for a test.
const LIMIT_ENV: &str = "CLAUDE_KIT_CODEX_LIMIT_MS";

/// The calls one event stands for. Codex gives a patch sent through the shell in the simplest form as an `apply_patch` too; in
/// any other form it shows the shell call alone, so that one stands for the edits as well.
fn calls(event: Event, payload: &Value, in_powershell: bool, env: &Env) -> Result<Vec<Value>, String> {
    let text = payload["tool_input"]["command"].as_str().unwrap_or("");
    let cwd = payload["cwd"].as_str().unwrap_or("");
    let mut calls = Vec::new();
    let edits = if payload["tool_name"] == PATCH {
        patch::edits(text, cwd)?
    } else {
        let mut call = payload.clone();
        let is_shell = payload["tool_name"] == "Bash";
        if is_shell && in_powershell {
            call["tool_name"] = "PowerShell".into();
        }
        calls.push(call);
        let shell = if in_powershell { "powershell" } else { "bash" };
        match if is_shell { patch::in_shell(text, cwd, shell, env) } else { Ok(Vec::new()) } {
            Err(why) if event == Event::PreToolUse => return Err(format!("{why}; send the patch with the apply_patch tool, not through the shell")),
            found => found.unwrap_or_default(),
        }
    };
    let edits = if event == Event::PreToolUse { edits } else { patch::files(edits) };
    let call = |edit: patch::Edit| {
        let mut call = payload.clone();
        call["tool_name"] = Value::from(edit.tool);
        call["tool_input"] = edit.input;
        if event == Event::PostToolUse && edit.tool == "Write" {
            call["tool_response"] = json!({ "type": "create" });
        }
        call
    };
    calls.extend(edits.into_iter().map(call));
    Ok(calls)
}

fn has_hooks(event: Event, call: &Value) -> bool {
    let subject = if event == Event::SessionStart { &call["source"] } else { &call["tool_name"] };
    !wiring::hooks_for(event, subject.as_str().unwrap_or("")).is_empty()
}

/// Judges the event `raw` holds and gives what to print. `event` is the one the wiring names, for a payload that cannot be read.
pub fn answer(event: Event, raw: &str, in_powershell: bool, env: &Env) -> String {
    let until = Instant::now() + env.get(LIMIT_ENV).and_then(|ms| ms.parse().ok()).map_or(LIMIT, Duration::from_millis);
    let mut said = Said::default();
    let payload = match stdin::parse_payload(raw) {
        Ok(payload) => payload,
        Err(why) => {
            said.unanswered(event, &why.to_string());
            return reply(said, event, None);
        }
    };
    // Codex hashes the plugin's folder and drops the approval of its hooks when a file there changes. The hooks keep their
    // caches in the folder this names, and in the kit folder when it names none.
    let mut env = env.clone();
    env.remove("CLAUDE_PLUGIN_ROOT");
    let judged = calls(event, &payload, in_powershell, &env).and_then(|calls| {
        let calls: Vec<Value> = calls.into_iter().filter(|call| has_hooks(event, call)).collect();
        let root = own_root().ok_or("the kit folder of the program is gone")?;
        let asked = Asked { place: Place::of(&env), root: &root, env: &env, until };
        for call in calls {
            said.hear(event, &ask(&asked, event.name(), &call, payload["cwd"].as_str().unwrap_or("")).map_err(|error| error.to_string())?);
        }
        Ok(())
    });
    if let Err(why) = judged {
        said.unanswered(event, &why);
    }
    reply(said, event, stdin::shell_command(&payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_is_judged_by_file_and_hunk_before_and_by_file_after() {
        let patch = "*** Begin Patch\n*** Add File: a\n+1\n*** Update File: b\n@@\n-1\n+2\n@@\n-3\n+4\n*** End Patch";
        let payload = json!({ "tool_name": PATCH, "tool_use_id": "t1", "cwd": "/repo", "tool_input": { "command": patch }, "tool_response": "Done!" });
        let env = Env::from_process();
        let named = |event| calls(event, &payload, true, &env).unwrap().iter().map(|call| call["tool_name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(named(Event::PreToolUse), ["Write", "Edit", "Edit"]);
        assert_eq!(named(Event::PostToolUse), ["Write", "Edit"]);
        let empty = json!({ "tool_name": PATCH, "cwd": "/repo", "tool_input": { "command": "nothing" } });
        assert!(calls(Event::PreToolUse, &empty, true, &env).is_err());
    }

    #[test]
    fn a_shell_call_that_holds_a_patch_is_judged_as_both() {
        let env = Env::from_process();
        let named = |event, command: &str| {
            let payload = json!({ "tool_name": "Bash", "cwd": if cfg!(windows) { "C:\\repo" } else { "/repo" }, "tool_input": { "command": command } });
            calls(event, &payload, true, &env).map(|calls| calls.iter().map(|call| call["tool_name"].as_str().unwrap().to_string()).collect::<Vec<_>>())
        };
        let patch = "@'\n*** Begin Patch\n*** Add File: a\n+1\n*** End Patch\n'@ | apply_patch";
        assert_eq!(named(Event::PreToolUse, patch).unwrap(), ["PowerShell", "Write"]);
        let unread = "apply_patch \"*** Begin Patch`n*** Add File: a`n+1`n*** End Patch\"";
        assert!(named(Event::PreToolUse, unread).unwrap_err().contains("with the apply_patch tool"));
        assert_eq!(named(Event::PostToolUse, unread).unwrap(), ["PowerShell"], "it is over");
    }

    #[test]
    fn a_shell_call_is_judged_as_one_of_the_shell_it_runs_in() {
        let payload = json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } });
        let env = Env::from_process();
        let tool = |in_powershell| calls(Event::PreToolUse, &payload, in_powershell, &env).unwrap()[0]["tool_name"].clone();
        assert_eq!((tool(true), tool(false)), ("PowerShell".into(), "Bash".into()));
    }

    #[test]
    fn a_payload_that_cannot_be_read_refuses_a_call_and_lets_a_turn_end() {
        let env = Env::from_process();
        assert!(answer(Event::PreToolUse, "<html>", false, &env).contains("\"deny\""));
        assert!(answer(Event::Stop, "", false, &env).starts_with("{\"systemMessage\":"));
    }
}
