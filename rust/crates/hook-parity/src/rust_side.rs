//! Runs a check of `hook-core` inside a fixture and gives what its hook would have ended with.

use std::time::{Duration, Instant};

use hook_core::{Answer, Call, Check, Event, Payload};
use kit_base::{jstext, Clock};
use serde_json::{json, Map, Value};

use crate::side::{kit_root, Side};
use crate::Outcome;

const CHECK_TIME: Duration = Duration::from_secs(60);

/// The channels of an [`Answer`] as one exit status and two texts, by the table in `hook_core::answer`. A refusal is
/// status 2. A check that failed is status 1 with its message, which no JavaScript hook's output matches.
fn render(event: Event, answer: Answer) -> Outcome {
    let mut stderr = answer.notes;
    for fault in &answer.faults {
        stderr.push_str(&format!("fault of {}: {}\n", fault.check, fault.message));
    }
    let mut document = Map::new();
    if let Some(message) = answer.user_message {
        document.insert("systemMessage".to_string(), Value::from(message));
    }
    let mut output = Map::new();
    if let Some(context) = answer.context {
        output.insert("additionalContext".to_string(), Value::from(context));
    }
    if let Some(input) = answer.changed_input {
        output.insert("updatedInput".to_string(), Value::Object(input));
    }
    if !output.is_empty() {
        let mut named = Map::new();
        named.insert("hookEventName".to_string(), json!(event.name()));
        named.extend(output);
        document.insert("hookSpecificOutput".to_string(), Value::Object(named));
    }
    let mut stdout = answer.printed;
    if !document.is_empty() {
        stdout.push_str(&jstext::to_json(&Value::Object(document)));
    }
    let status = match answer.refusal {
        Some(text) => {
            stderr.push_str(&text);
            2
        }
        None => 0,
    };
    Outcome { status, stdout, stderr }
}

pub fn run_rust(check: &dyn Check, payload: &Value, side: &Side) -> Outcome {
    let payload = Payload::from_value(payload.clone()).expect("a case names its event");
    let event = payload.event();
    let call = Call {
        payload,
        env: side.env.clone(),
        clock: Clock::system(),
        cwd: side.repo.clone(),
        command_dir: String::new(),
        kit_root: kit_root(),
        deadline: Instant::now() + CHECK_TIME,
    };
    match check.run(&call) {
        Ok(answer) => render(event, answer),
        Err(error) => Outcome { status: 1, stderr: format!("{}: {error}\n", check.check_id()), ..Outcome::default() },
    }
}
