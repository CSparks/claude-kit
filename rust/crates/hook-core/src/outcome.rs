//! An answer as the hook script would have ended: one exit status and two texts. The service, the old launcher and the
//! comparison with the JavaScript all speak this form.

use kit_base::jstext;
use kit_store::tickets::check_fault::{self, Ending, Faults};
use serde_json::{Map, Value};

use crate::answer::{Answer, Fault};
use crate::call::Call;
use crate::check::{Check, Verdict};
use crate::payload::Event;

pub const PASSED: i32 = 0;
/// A check that ended by a panic, as an uncaught exception ends a script.
pub const CRASHED: i32 = 1;
pub const REFUSED: i32 = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Files kit tickets, `fileKitBug` arguments, and gives one id per ticket, "" where none was filed.
pub type Filer<'a> = &'a (dyn Fn(&[Value]) -> Vec<String> + Sync);

/// The filer of a live call: the JavaScript one, which starts a process.
pub fn file_tickets(call: &Call, tickets: &[Value]) -> Vec<String> {
    check_fault::file_tickets(&call.env, &call.kit_root, &call.cwd, tickets)
}

fn document(event: Event, answer: &mut Answer) -> Map<String, Value> {
    let mut document = Map::new();
    if let Some(message) = answer.user_message.take() {
        document.insert("systemMessage".to_string(), Value::from(message));
    }
    let mut output = Map::new();
    if let Some(context) = answer.context.take() {
        output.insert("additionalContext".to_string(), Value::from(context));
    }
    if let Some(input) = answer.changed_input.take() {
        output.insert("updatedInput".to_string(), Value::Object(input));
    }
    if !output.is_empty() {
        let mut named = Map::new();
        named.insert("hookEventName".to_string(), Value::from(event.name()));
        named.extend(output);
        document.insert("hookSpecificOutput".to_string(), Value::Object(named));
    }
    document
}

fn faults_of(check: &dyn Check, faults: Vec<Fault>) -> Faults {
    let mut kept = Faults::default();
    for fault in faults {
        kept.check_fault(check_fault::Fault {
            gate: check.name().to_string(),
            check: fault.check,
            name: String::new(),
            message: fault.message,
            stack: String::new(),
        });
    }
    kept
}

/// The channels of a verdict by the table in [`crate::answer`]. Every fault is filed and told as `checkFault` does it:
/// beside the refusal, in the event's context, or kept for the next prompt.
pub fn outcome_of(check: &dyn Check, verdict: Verdict, call: &Call, file: Filer) -> Outcome {
    let mut answer = verdict.unwrap_or_else(|error| Answer::pass().fault(check.check_id(), error));
    let mut faults = faults_of(check, std::mem::take(&mut answer.faults));
    let warnings = std::mem::take(&mut answer.warnings);
    if answer.is_refusal() || !call.event().carries_context() {
        answer.notes.push_str(&warnings);
    } else if !jstext::trim(&warnings).is_empty() {
        answer = answer.context(jstext::trim(&warnings));
    }
    let document = document(call.event(), &mut answer);
    let mut stdout = answer.printed;
    if !document.is_empty() {
        stdout.push_str(&jstext::to_json(&Value::Object(document)));
    }
    let mut stderr = answer.notes;
    let status = match answer.refusal {
        Some(text) => {
            stderr.push_str(&text);
            REFUSED
        }
        None => PASSED,
    };
    if faults.is_empty() {
        return Outcome { status, stdout, stderr };
    }
    let ids = file(&faults.tickets(&call.cwd));
    let ending = Ending { code: status, event: call.event().name(), session: call.payload.session_id(), written_before: false, held: &stdout };
    let told = faults.announce(&call.env, &ids, ending);
    Outcome { status, stdout: told.stdout, stderr: stderr + &told.stderr }
}
