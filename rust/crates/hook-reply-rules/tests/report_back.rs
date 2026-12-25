//! An order to come back is an ask, a status sentence is not, and nothing the gate suggests is one (KIT-T2310).

use hook_reply_rules::prose_ask::prose_ask_matches;
use hook_reply_rules::prose_ask_rewording::{rewording_for, REWORDINGS};

#[test]
fn every_wording_the_gate_can_suggest_passes_the_gate() {
    for (_, rewording) in &REWORDINGS {
        assert_eq!(prose_ask_matches(rewording.example), [], "{}", rewording.example);
    }
}

#[test]
fn an_order_to_him_to_come_back_is_an_ask() {
    for text in [
        "When the deploy is done, report here to resume.",
        "The deploy is running. When it finishes, report back.",
        "Once it is up, please reply here.",
        "Ping me when the deploy is done.",
        "To resume, report back here.",
        "After the restart, just come back here and the work goes on.",
        "- Report back when the build has ended.",
        "Wait for the deploy and report here.",
        "You can report here to continue.",
        "When the deploy is done, check back.",
    ] {
        let found = prose_ask_matches(text);
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(rewording_for(&found[0].phrase).example, "The deploy is still running.", "{text}: {}", found[0].phrase);
    }
}

#[test]
fn ordinary_status_sentences_pass() {
    for text in [
        "The deploy is still running.",
        "The agent reports back when the build ends.",
        "I will run the tests and report back here.",
        "The writers report here as each lane lands, then report back.",
        "When the build ends, the agent reports back.",
        "Each lane will report back to the coordinator.",
        "Report here: D:/dev/kit/target/report.md",
        "The report here covers all four tickets.",
        "Check the log here; it is clean.",
        "The service does not report back when it is down.",
        "Nothing waits on a reply here.",
    ] {
        assert_eq!(prose_ask_matches(text), [], "{text}");
    }
}
