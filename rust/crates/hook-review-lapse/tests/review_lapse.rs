//! When the sweep is started and what it says, and the comparison with the JavaScript. The JavaScript hook has no test
//! file of its own; the rule and the sweep are tested beside their scripts.

use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, Side};
use hook_review_lapse::CHECK;
use serde_json::{json, Value};

/// A review entry long past the lapse age, and one the test clock has not reached.
const LONG_AGO: &str = "2020-01-01";
const NOT_YET: &str = "2099-01-01";

fn start() -> Value {
    json!({ "hook_event_name": "SessionStart", "source": "startup" })
}

fn ticket(id: &str, status: &str, entered: &str, after: &str) -> String {
    format!(
        "---\nid: {id}\ntitle: a thing\ntype: task\nstatus: {status}\ncreated: {LONG_AGO}T00:00:00Z\nupdated: {LONG_AGO}T00:00:00Z\n---\n\n## Description\nx\n\n## History\n- [{entered} 10:00] (status) doing → review\n{after}"
    )
}

/// True when a start says nothing in a repo holding `tickets`. The kit folder has no sweep script, so no line can come
/// from one.
fn silent(tickets: &[String]) -> bool {
    let repo = TempDir::new("lapse");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    for (at, text) in tickets.iter().enumerate() {
        repo.write(&format!(".ai/tickets/KIT-T00{at}-a.md"), text);
    }
    let answer = TestCall::new(start()).cwd(&repo.path("")).kit_root(&repo.path("")).run(CHECK).expect("never a fault");
    answer.printed.is_empty() && answer.notes.is_empty() && answer.faults.is_empty()
}

#[test]
fn a_repo_with_nothing_lapsed_says_nothing() {
    assert!(silent(&[]));
    assert!(silent(&[ticket("KIT-T001", "done", LONG_AGO, "")]));
    assert!(silent(&[ticket("KIT-T001", "review", NOT_YET, "")]));
}

#[test]
fn a_lapsed_ticket_is_closed_and_counted_as_the_javascript_does() {
    let seed = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T001-a.md", &ticket("KIT-T001", "review", LONG_AGO, ""));
        let answered = "- [2020-01-03 10:00] (comment) user: not yet\n";
        side.write("repo/.ai/tickets/KIT-T002-b.md", &ticket("KIT-T002", "review", LONG_AGO, answered));
    };
    let reports = check_cases(CHECK, seed, &[start()]);
    assert_eq!(reports[0].javascript.stdout, "lapsed 1 review tickets (KIT-D107)\n");
    assert_eq!(reports[0].rust.stdout, reports[0].javascript.stdout);
}

#[test]
fn it_answers_as_the_javascript_does_when_nothing_lapsed() {
    let kept = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T001-a.md", &ticket("KIT-T001", "todo", LONG_AGO, ""));
        side.write("repo/.ai/tickets/INDEX.md", "# Tickets\n");
    };
    let reports = check_cases(CHECK, kept, &[start()]);
    assert!(reports[0].javascript.stdout.is_empty());
    check_cases(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted"), &[start()]);
}
