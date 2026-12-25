//! Stop (hooks/process-failure-dispatch.mjs): a captured or filed process failure with no fix agent dispatched blocks
//! once per capture or filing.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{field, main_thread_stop, reached, session, shell_commands};
use kit_base::jstext;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::process_failure_filings::{pending_filings, settle_filings};
use regex::Regex;
use serde_json::Value;

pub const CHECK: &dyn Check = &ProcessFailureDispatch;

const CHECK_ID: &str = "process-failure-dispatch";
const DISPATCH_TOOLS: [&str; 3] = ["Agent", "Task", "SendMessage"];
const CAPTURE_SHOWN_UNITS: usize = 160;
const RULE: &str = "His rule: every process failure is followed by dispatching an agent to fix the cause or build the prevention. A capture alone\n\
does not close one. Dispatch it now (q gates agent for the tags); a kit-side cause goes to the standing kit agent.";

static CAPTURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?-u:\b)(?:cap|t new)(?-u:\b)[^\n]*process[ -]failure").expect("fixed pattern"));

pub struct ProcessFailureDispatch;

fn capture_message(capture: &str) -> String {
    let squashed = capture.split(jstext::is_space).collect::<Vec<_>>();
    // Each run of white space reads as one space, the ends kept.
    let mut shown = String::new();
    for (i, part) in squashed.iter().enumerate() {
        if part.is_empty() && i != 0 && i + 1 != squashed.len() {
            continue;
        }
        if i != 0 {
            shown.push(' ');
        }
        shown.push_str(part);
    }
    let units: Vec<u16> = shown.encode_utf16().take(CAPTURE_SHOWN_UNITS).collect();
    format!(
        "\nProcess failure captured with no fix agent dispatched (KIT-D168, extends KIT-D145):\n  {}\n{RULE}",
        String::from_utf16_lossy(&units)
    )
}

/// A field as a template literal writes it.
fn written(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => jstext::number_text(n.as_f64().unwrap_or(f64::NAN)),
        Some(other) => other.to_string(),
    }
}

fn filed_id(filing: &Value) -> Option<String> {
    let id = filing.get("id").filter(|id| !matches!(id, Value::Null | Value::Bool(false)) && id.as_str() != Some(""));
    id.map(|id| written(Some(id)))
}

fn filing_message(filings: &[Value]) -> String {
    let mut lines = vec![String::new(), "Process failure filed by a gate with no fix agent dispatched (KIT-D168, KIT-T1742):".to_string()];
    lines.extend(filings.iter().map(|f| {
        let filed = filed_id(f).map_or_else(|| " (not filed: no kit store)".to_string(), |id| format!(" filed {id}"));
        format!("  {}{filed}", written(f.get("gate")))
    }));
    lines.push(RULE.to_string());
    lines.join("\n")
}

fn block(call: &Call, text: &str) -> Answer {
    Answer::refuse(format!("{text}\n{}", exclude_footer(CHECK_ID, &call.transcript())))
}

impl Check for ProcessFailureDispatch {
    fn name(&self) -> &'static str {
        "process-failure-dispatch"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !main_thread_stop(call, CHECK_ID) {
            return Ok(Answer::pass());
        }
        let id = field(call, "session_id");
        if reached(call, &DISPATCH_TOOLS) {
            settle_filings(id, call.clock.now_ms, &call.env);
            return Ok(Answer::pass());
        }
        let session = session(call);
        if let Some(capture) = shell_commands(call).into_iter().find(|command| CAPTURE.is_match(command)) {
            if first_sighting(&format!("process-failure-dispatch-{session}"), &capture, &call.env) {
                return Ok(block(call, &capture_message(&capture)));
            }
        }
        let filings = pending_filings(id, &call.env);
        if let Some(newest) = filings.last() {
            let finding = format!("{}:{}:{}", written(newest.get("at")), written(newest.get("gate")), written(newest.get("id")));
            if first_sighting(&format!("process-failure-filed-{session}"), &finding, &call.env) {
                return Ok(block(call, &filing_message(&filings)));
            }
        }
        Ok(Answer::pass())
    }
}
