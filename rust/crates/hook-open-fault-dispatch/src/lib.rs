//! Stop (hooks/open-fault-dispatch.mjs): a reply that names open faults while nothing works them blocks once per
//! sentence.

mod live_work;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::open_fault_report::{known_kit_bug, open_fault_reports};
use hook_reply_rules::quiet_advice::ask_or_quiet;
use hook_reply_rules::red_by_design_match::unlisted_reports;
use hook_reply_rules::red_test_report::red_test_reports;
use hook_reply_rules::stop::{closing_text, main_thread_stop, reached, session, unmarked};
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::red_by_design::read_entries;

pub use live_work::has_live_work;

pub const CHECK: &dyn Check = &OpenFaultDispatch;

const CHECK_ID: &str = "open-fault-dispatch";
/// A question that reached him, or a message that resumed an agent.
const ANSWERING_TOOLS: [&str; 3] = ["AskUserQuestion", "request_user_input", "SendMessage"];
const SENTENCE_SHOWN_UNITS: usize = 200;
const DAY_LINES: [&str; 2] = [
    "Or put the genuine choice in an AskUserQuestion (summary first, recommended option first) while the work goes on.",
    "A fault outside the signed bill of work: ask him to sign it in, in the same questionnaire.",
];

pub struct OpenFaultDispatch;

fn message(call: &Call, sentence: &str, phrase: &str) -> String {
    let shown: Vec<u16> = sentence.encode_utf16().take(SENTENCE_SHOWN_UNITS).collect();
    let mut lines = vec![
        String::new(),
        format!("Open faults and no agent working them (KIT-T1611, RDG-D194): your closing reply says \"{phrase}\":"),
        format!("  \"{}\"", String::from_utf16_lossy(&shown)),
        "Known open faults are worked without waiting to be asked again: a status answer or a relayed report never ends the turn idle".into(),
        "while faults stay open, and no agent on the roster is live. Dispatch the next fault THIS turn (q gates agent for the tags; one writer at".into(),
        "a time, read-only diagnosis alongside, RDG-D137).".into(),
    ];
    lines.extend(ask_or_quiet(&call.root(), DAY_LINES.map(str::to_string).to_vec(), &call.env, call.clock));
    lines.join("\n")
}

impl Check for OpenFaultDispatch {
    fn name(&self) -> &'static str {
        "open-fault-dispatch"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !main_thread_stop(call, CHECK_ID) {
            return Ok(Answer::pass());
        }
        let reply = unmarked(&closing_text(call), CHECK_ID, true);
        let fault = open_fault_reports(&reply).into_iter().next().map(|r| (r.sentence, r.phrase));
        let report = fault.or_else(|| {
            let red = unlisted_reports(red_test_reports(&reply, false), &reply, &read_entries(&call.root()));
            red.into_iter().next().map(|r| (r.sentence, r.phrase))
        });
        let kit = known_kit_bug(&reply);
        if report.is_none() && kit.is_none() {
            return Ok(Answer::pass());
        }
        let worked = reached(call, &ANSWERING_TOOLS) || has_live_work(call);
        if let Some((sentence, phrase)) = report.filter(|_| !worked) {
            if first_sighting(&format!("open-fault-dispatch-{}", session(call)), &sentence, &call.env) {
                return Ok(Answer::refuse(format!("{}\n{}", message(call, &sentence, &phrase), exclude_footer(CHECK_ID, &call.transcript()))));
            }
        }
        // A reply that says no fix runs is believed whatever else is live.
        let unfixed = kit.filter(|(sentence, says_unfixed)| {
            (*says_unfixed || !worked) && first_sighting(&format!("known-kit-bug-{}", session(call)), sentence, &call.env)
        });
        Ok(unfixed.map_or_else(Answer::pass, |(sentence, _)| Answer::pass().note(&unfixed_kit_bug(&sentence))))
    }
}

fn unfixed_kit_bug(sentence: &str) -> String {
    let shown: Vec<u16> = sentence.encode_utf16().take(SENTENCE_SHOWN_UNITS).collect();
    format!(
        "⚠ A known kit bug with no fix running is a process failure (KIT-D229): your closing reply says\n  \"{}\"\nDispatch its fix agent this turn, or resume the standing kit agent with it.\n",
        String::from_utf16_lossy(&shown)
    )
}
