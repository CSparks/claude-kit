//! When the sweep is started and what it says, and the comparison with the JavaScript. The JavaScript hook has no test
//! file of its own; the rule and the sweep are tested beside their scripts.

use std::sync::atomic::{AtomicU32, Ordering};

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Budget, Call, Check, Verdict};
use hook_parity::{check_cases, Pair, Side};
use hook_review_lapse::{ReviewLapse, CHECK};
use kit_background_facts::{Facts, Job};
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

/// Reads the store at `root` into the database at `db`, with the JavaScript hydrate.
fn hydrate(root: &str, db: &str) {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let ran = std::process::Command::new("node").arg(script).args(["--root", root, "--db", db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}

fn adopted_repo(name: &str) -> TempDir {
    let repo = TempDir::new(name);
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    repo
}

fn call_in(repo: &TempDir) -> TestCall {
    TestCall::new(start()).cwd(&repo.path("")).env("CLAUDE_KIT_DB", &repo.path("db.sqlite")).env("CLAUDE_KIT_TURN_STATE", &repo.path("state"))
}

/// True when a start says nothing in a repo holding `tickets`. The kit folder has no sweep script, so no line can come
/// from one.
fn silent(tickets: &[String]) -> bool {
    let repo = adopted_repo("lapse");
    for (at, text) in tickets.iter().enumerate() {
        repo.write(&format!(".ai/tickets/KIT-T00{at}-a.md"), text);
    }
    // A project with no item at all is not in the database, so one stands for it.
    repo.write(".ai/notes/KIT-N001.md", "---\nid: KIT-N001\n---\n");
    hydrate(&repo.path(""), &repo.path("db.sqlite"));
    let answer = call_in(&repo).kit_root(&repo.path("")).run(CHECK).expect("never a fault");
    answer.printed.is_empty() && answer.notes.is_empty() && answer.faults.is_empty()
}

#[test]
fn a_repo_with_nothing_lapsed_says_nothing() {
    assert!(silent(&[]));
    assert!(silent(&[ticket("KIT-T001", "done", LONG_AGO, "")]));
    assert!(silent(&[ticket("KIT-T001", "review", NOT_YET, "")]));
}

#[test]
fn a_start_with_nothing_lapsed_starts_no_program_and_stays_in_its_time() {
    let repo = adopted_repo("lapse-cost");
    for at in 0..100 {
        repo.write(&format!(".ai/tickets/KIT-T{at:03}-a.md"), &ticket(&format!("KIT-T{at:03}"), "review", NOT_YET, ""));
    }
    hydrate(&repo.path(""), &repo.path("db.sqlite"));
    // Written behind the database: a hook that lists no folder does not find it, lapsed as it is.
    repo.write(".ai/tickets/KIT-T900-a.md", &ticket("KIT-T900", "review", LONG_AGO, ""));
    let answer = call_in(&repo).assert_within(CHECK, CHECK.budget()).expect("never a fault");
    assert!(answer.printed.is_empty() && answer.notes.is_empty());
}

#[test]
fn a_ticket_archived_behind_the_database_does_not_end_the_look() {
    let repo = adopted_repo("lapse-moved");
    for id in ["KIT-T001", "KIT-T002", "KIT-T003"] {
        repo.write(&format!(".ai/tickets/{id}-a.md"), &ticket(id, "review", if id == "KIT-T002" { LONG_AGO } else { NOT_YET }, ""));
    }
    hydrate(&repo.path(""), &repo.path("db.sqlite"));
    for id in ["KIT-T001", "KIT-T003"] {
        std::fs::remove_file(repo.path(&format!(".ai/tickets/{id}-a.md"))).expect("moved");
    }
    static SWEEPS: AtomicU32 = AtomicU32::new(0);
    static COUNTED: Facts = Facts::starting_with(|_| {
        SWEEPS.fetch_add(1, Ordering::Relaxed);
    });
    let check = ReviewLapse { facts: &COUNTED };
    call_in(&repo).kit_root(&repo.path("")).assert_within(&check, Budget::ORDINARY).expect("never a fault");
    assert!(SWEEPS.load(Ordering::Relaxed) > 0, "the sweep is started for the lapsed one, off the start's path");
}

#[test]
fn no_database_is_said_once_and_passes() {
    let repo = adopted_repo("lapse-absent");
    // A home of its own, where the record of what was said is kept.
    repo.write("home/.claude/keep", "");
    let call = || call_in(&repo).env("USERPROFILE", &repo.path("home")).env("HOME", &repo.path("home"));
    let first = call().run(CHECK).expect("never a fault");
    assert!(first.notes.contains("could not check"), "{first:?}");
    assert!(call().run(CHECK).expect("never a fault").notes.is_empty());
}

/// The check with what the session's next event tells of it, as the JavaScript says it at the start.
struct WithNews;

static INLINE: Facts = Facts::starting_with(Job::run);

impl Check for WithNews {
    fn name(&self) -> &'static str {
        CHECK.name()
    }

    fn check_id(&self) -> &'static str {
        CHECK.check_id()
    }

    fn run(&self, call: &Call) -> Verdict {
        let answer = ReviewLapse { facts: &INLINE }.run(call)?;
        assert!(answer.printed.is_empty(), "the start says nothing yet: {answer:?}");
        let news = INLINE.news(call.payload.session_id(), call.clock.now_ms);
        assert!(INLINE.news(call.payload.session_id(), call.clock.now_ms).is_empty(), "it is told once");
        Ok(news.iter().fold(answer, |answer, line| answer.print(&format!("{line}\n"))))
    }
}

/// Starts at most 6 programs, each of which ends by itself.
#[test]
fn a_lapsed_ticket_is_closed_and_counted_as_the_javascript_does() {
    let seed = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T001-a.md", &ticket("KIT-T001", "review", LONG_AGO, ""));
        let answered = "- [2020-01-03 10:00] (comment) user: not yet\n";
        side.write("repo/.ai/tickets/KIT-T002-b.md", &ticket("KIT-T002", "review", LONG_AGO, answered));
        hydrate(&side.repo, &format!("{}/kit.sqlite", side.dir));
    };
    // The sweep's item cache is named by a hash of the repo's path, which differs between the two sides, so what is
    // compared is the status, the line said and the status each ticket is left in.
    let pair = Pair::new(seed);
    let report = pair.compare(&WithNews, |_| json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "lapse" }));
    assert_eq!((report.javascript.status, report.rust.status), (0, 0), "{report:#?}");
    assert_eq!(report.javascript.stdout, "lapsed 1 review tickets (KIT-D107)\n");
    assert_eq!(report.rust.stdout, report.javascript.stdout);
    let statuses = |side: &Side| {
        ["tickets/archive/KIT-T001-a.md", "tickets/KIT-T001-a.md", "tickets/KIT-T002-b.md"].map(|name| {
            let text = std::fs::read_to_string(format!("{}/.ai/{name}", side.repo)).ok()?;
            text.lines().find(|line| line.starts_with("status:")).map(str::to_string)
        })
    };
    assert_eq!(statuses(&pair.sides[1]), statuses(&pair.sides[0]));
}

#[test]
fn it_answers_as_the_javascript_does_when_nothing_lapsed() {
    let kept = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T001-a.md", &ticket("KIT-T001", "todo", LONG_AGO, ""));
        side.write("repo/.ai/tickets/INDEX.md", "# Tickets\n");
        hydrate(&side.repo, &format!("{}/kit.sqlite", side.dir));
    };
    let report = Pair::new(kept).compare(CHECK, |_| start());
    assert!(report.javascript.stdout.is_empty() && report.rust.stdout.is_empty(), "{report:#?}");
    // Reading the database leaves its own side files in the fixture.
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: kit.sqlite"), "{why}");
    }
    check_cases(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted"), &[start()]);
}
