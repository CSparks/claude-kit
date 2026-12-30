//! Stop (hooks/red-test-dispatch.mjs): a reply or capture that reports failing tests, in a turn that dispatched no fix
//! agent, blocks once per report.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::red_by_design_match::unlisted_reports;
use hook_reply_rules::red_test_report::{explains_fix, red_test_reports, RedReport};
use hook_reply_rules::stop::{closing_text, main_thread_stop, reached, session, shell_commands, unmarked};
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::red_by_design::read_entries;
use regex::Regex;

pub const CHECK: &dyn Check = &RedTestDispatch;

const CHECK_ID: &str = "red-test-dispatch";
const DISPATCH_TOOLS: [&str; 3] = ["Agent", "Task", "SendMessage"];
const SENTENCE_SHOWN_UNITS: usize = 200;

static CAPTURE_SEGMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:cap\s+\w+|t\s+new)(?-u:\b)|(?-u:\b)cap\.mjs(?-u:\b)").expect("fixed pattern"));

pub struct RedTestDispatch;

fn is_capture(command: &str) -> bool {
    command.split([';', '&', '|', '\n']).any(|segment| CAPTURE_SEGMENT.is_match(segment))
}

fn message(report: &RedReport, source: &str) -> String {
    let shown: Vec<u16> = report.sentence.encode_utf16().take(SENTENCE_SHOWN_UNITS).collect();
    [
        String::new(),
        format!("Red test reported with no fix agent dispatched (KIT-T1484, extends KIT-D168): {source} says \"{}\":", report.phrase),
        format!("  \"{}\"", String::from_utf16_lossy(&shown)),
        "A failing test is a fault to fix, not a note: a capture or a relayed hand-back closes nothing. Dispatch a fix agent THIS turn for each".into(),
        "failure group (q gates agent for the tags; one agent per root cause, the failing test named in the brief). A failure that already has".into(),
        "a fix agent running: say so in the reply (\"the fix agent for X is already running\"). A fix landing in this same turn: say \"fixed\".".into(),
        "A test red by design (a ruling or a signed-later fix): t red-by-design add <test> --decided-by <id> --reason \"<why>\" [--owner <who>]; a closing reply naming a listed test passes (a capture does not).".into(),
    ]
    .join("\n")
}

impl Check for RedTestDispatch {
    fn name(&self) -> &'static str {
        "red-test-dispatch"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !main_thread_stop(call, CHECK_ID) {
            return Ok(Answer::pass());
        }
        let reply = unmarked(&closing_text(call), CHECK_ID, true);
        let replied = unlisted_reports(red_test_reports(&reply, false), &reply, &read_entries(&call.root()));
        let report = match replied.into_iter().next() {
            Some(report) => Some((report, "your closing reply")),
            None => {
                let captures = shell_commands(call).into_iter().filter(|command| is_capture(command));
                captures.flat_map(|command| red_test_reports(&command, true)).next().map(|report| (report, "a capture"))
            }
        };
        let Some((report, source)) = report else {
            return Ok(Answer::pass());
        };
        if reached(call, &DISPATCH_TOOLS) || explains_fix(&reply) {
            return Ok(Answer::pass());
        }
        if !first_sighting(&format!("red-test-dispatch-{}", session(call)), &report.sentence, &call.env) {
            return Ok(Answer::pass());
        }
        Ok(Answer::refuse(format!("{}\n{}", message(&report, source), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
