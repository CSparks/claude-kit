//! Stop (hooks/request-gate.mjs): a turn that answers a request without recording it anywhere is held once.

mod asked;
mod routed;
mod signal;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{digest, field, set};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::{jstext, Env};
use kit_store::cache::say_once;
use kit_store::config::load_capture_config;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::{json, Value};

pub const CHECK: &dyn Check = &RequestGate;

const CHECK_ID: &str = "request-capture";
const PROMPT_SLOT: &str = "request-capture";
const ROUTED_SLOT: &str = "request-gate-routed";
const FIRED_SLOT: &str = "request-gate-fired";
const ROUTED_KEYS_MAX: usize = 50;
const PROMPT_KEY_UNITS: usize = 200;
const QUOTE_UNITS: usize = 120;

pub struct RequestGate;

fn keys(state: &Value) -> Vec<String> {
    state["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The user's id as the JavaScript names the state folder after it; none on Windows.
fn user_id(env: &Env) -> Option<u32> {
    #[cfg(unix)]
    return std::fs::metadata(env.home_dir()).ok().map(|home| std::os::unix::fs::MetadataExt::uid(&home));
    #[cfg(not(unix))]
    {
        let _ = env;
        None
    }
}

fn units(text: &str, most: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(most).collect::<Vec<u16>>())
}

impl Check for RequestGate {
    fn name(&self) -> &'static str {
        "request-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let defaults: Vec<String> = signal::DEFAULT_SIGNALS.iter().map(|s| s.to_string()).collect();
        let config = load_capture_config(&root, &defaults);
        if !config.enabled || path_excluded(&root, CHECK_ID, ".ai/inbox") {
            return Ok(Answer::pass());
        }
        let turn = digest(call).map(|digest| asked::asked(&digest)).unwrap_or_default();
        let uid = user_id(&call.env);
        let turns = TurnStore { dir: state_dir(&call.env, uid), uid, dry_run: is_gate_dry_run(&call.env) };
        let snapshot = turns.read(&root, PROMPT_SLOT).unwrap_or_default();
        let kept_prompt = snapshot["prompt"].as_str().filter(|p| !asked::is_harness_prompt(p)).unwrap_or("");
        let prompt = if turn.prompt.is_empty() { kept_prompt.to_string() } else { turn.prompt.clone() };
        if prompt.is_empty() || !signal::is_request(&config.signals, &prompt) {
            return Ok(Answer::pass());
        }
        let at_ms = if turn.at_ms != 0 { turn.at_ms } else { snapshot["ts"].as_i64().unwrap_or(0) };
        let key = format!("{at_ms}:{}", units(&prompt, PROMPT_KEY_UNITS));
        let mut answered = keys(&turns.read(&root, ROUTED_SLOT).unwrap_or_default());
        if answered.contains(&key) {
            return Ok(Answer::pass());
        }
        let mut replies = turn.replies.join("\n");
        replies.push('\n');
        replies.push_str(field(call, "last_assistant_message"));
        let mut routed = routed::has_receipt(&replies) || routed::by_command(&turn.commands) || routed::by_dispatch(&turn.dispatched, &prompt);
        if !routed && at_ms != 0 {
            routed = match routed::captured(call, &root, at_ms) {
                Ok(found) => found || routed::routed_elsewhere(call, &root, at_ms, &turn.commands),
                // Without the database nothing can be said about the stores, so nothing is held.
                Err(why) => {
                    let said = say_once(&call.env, field(call, "session_id"), &why);
                    return Ok(said.map_or_else(Answer::pass, |said| Answer::pass().note(&said)));
                }
            };
        }
        if routed {
            answered.push(key);
            let newest = &answered[answered.len().saturating_sub(ROUTED_KEYS_MAX)..];
            turns.write(&root, &json!({ "keys": newest }), ROUTED_SLOT);
            return Ok(Answer::pass());
        }
        if turns.read(&root, FIRED_SLOT).is_some_and(|fired| fired["key"] == key.as_str()) {
            return Ok(Answer::pass());
        }
        turns.write(&root, &json!({ "key": key }), FIRED_SLOT);
        let flat = prompt.split(jstext::is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        let nudge = format!(
            "⚠ Possible un-captured request: \"{}\"\nRoute it (cap / a ticket / a decision) or add \"[no-capture: reason]\" to your reply, then stop.\n{}",
            units(&flat, QUOTE_UNITS),
            exclude_footer(CHECK_ID, &call.transcript())
        );
        Ok(if config.mode == "warn" { Answer::pass().note(&nudge) } else { Answer::refuse(nudge) })
    }
}
