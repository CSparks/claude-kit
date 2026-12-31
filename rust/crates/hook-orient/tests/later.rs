//! What a session hears after its start. Each run of git here is one after the other.

mod common;

use std::process::Command;

use common::{now_ms, Fixture};
use hook_orient::later::{new_agents, new_lines, new_state};
use hook_orient::live::Agent;
use hook_orient::worktree::State;
use hook_orient::Orient;
use kit_background_facts::{Facts, Job};
use serde_json::json;

const MINUTE: i64 = 60_000;
static FACTS: Facts = Facts::starting_with(Job::run);
static ORIENT: Orient = Orient { facts: &FACTS, wait: common::PATIENT };

fn commit(fixture: &Fixture, repo: &str, message: &str) {
    let who = ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", message];
    let done = Command::new("git").arg("-C").arg(fixture.dir.path(repo)).args(who).output().expect("git runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

/// Starts a session and gives what it hears of the project's git state then.
fn start(fixture: &Fixture, session: &str, at_ms: i64) -> (String, Vec<String>) {
    let payload = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": session, "cwd": fixture.dir.path("repo") });
    let call = fixture.call_of(payload).env("CLAUDE_KIT_RULES_APART", "1").now_ms(at_ms);
    let printed = call.run(&ORIENT).expect("orients").printed;
    (printed, FACTS.news(session, at_ms + 1_000).into_iter().filter(|line| line.starts_with("project (repo): ")).collect())
}

#[test]
fn a_session_after_a_pause_hears_once_what_happened_since() {
    let fixture = Fixture::new("later-pause");
    fixture.git(&["init", "-q", "-b", "main"]);
    commit(&fixture, "repo", "the first commit");
    fixture.git(&["clone", "-q", "--bare", ".", "../origin.git"]);
    fixture.git(&["remote", "add", "origin", "../origin.git"]);
    fixture.git(&["fetch", "-q"]);
    fixture.git(&["branch", "-q", "-u", "origin/main"]);
    let first = now_ms() - 60 * MINUTE;
    let (printed, heard) = start(&fixture, "s1", first);
    assert!(printed.contains("Recent commits: not checked yet"), "{printed}");
    assert!(heard.len() == 1 && heard[0].contains("the first commit"), "{heard:?}");

    fixture.git(&["clone", "-q", "../origin.git", "../other"]);
    commit(&fixture, "other", "from another machine");
    let pushed = Command::new("git").arg("-C").arg(fixture.dir.path("other")).args(["push", "-q"]).output().expect("git runs");
    assert!(pushed.status.success(), "{}", String::from_utf8_lossy(&pushed.stderr));
    commit(&fixture, "repo", "from another session");

    let (printed, heard) = start(&fixture, "s2", first + 62 * MINUTE);
    assert!(printed.contains("Recent commits (checked 1 hour ago)") && !printed.contains("from another session"), "{printed}");
    assert_eq!(heard.len(), 1, "{heard:?}");
    for wanted in ["from another session (1 in the last 60 min;", "DIVERGED FROM ORIGIN, ahead 1 / behind 1"] {
        assert!(heard[0].contains(wanted), "no {wanted:?} in {heard:?}");
    }
    assert!(!heard[0].contains("the first commit"), "{heard:?}");
    assert_eq!(FACTS.news("s2", first + 63 * MINUTE), Vec::<String>::new(), "once");

    let (_, heard) = start(&fixture, "s3", first + 62 * MINUTE + 5_000);
    assert_eq!(heard, Vec::<String>::new(), "a fresh answer was all there is");
}

#[test]
fn only_what_the_start_did_not_print_is_news() {
    let lines = |all: &[&str]| all.iter().map(|line| line.to_string()).collect::<Vec<_>>();
    let told = lines(&["  a.rs, 3 days old", "  b.rs, 2 h old"]);
    assert_eq!(new_lines("T", Some(told.clone()), lines(&["  a.rs, 4 days old", "  b.rs, 5 h old"])), None);
    assert_eq!(new_lines("T", Some(told), lines(&["  a.rs, 4 days old", "  c.rs", "  d.rs", "  e.rs"])).as_deref(), Some("T: c.rs; d.rs; +1 more"));
    assert_eq!(new_lines("T", None, Vec::new()), None);

    let state = |distance, dirty: &[&str]| State { distance, dirty: lines(dirty), ..State::default() };
    assert_eq!(new_state("r", Some(state(Some((0, 0)), &["M a"])), state(Some((0, 0)), &["M a"])), None);
    assert_eq!(new_state("r", Some(state(Some((0, 2)), &["M a"])), state(Some((0, 0)), &[])).as_deref(), Some("r: no longer behind origin; nothing uncommitted any more"));
    assert_eq!(new_state("r", None, state(Some((0, 3)), &["?? b"])).as_deref(), Some("r: behind origin by 3; uncommitted b"));
    let unfetched = || State { fetch_failed: true, ..state(Some((0, 0)), &[]) };
    assert_eq!(new_state("r", None, unfetched()).as_deref(), Some("r: the last fetch failed"));
    assert_eq!(new_state("r", Some(unfetched()), unfetched()), None);

    let agent = |id: &str, project: &str| -> Agent {
        serde_json::from_value(json!({ "id": id, "project": project, "kind": "worker", "model": "", "job": "", "row": "", "idle_min": 1,
            "description": format!("task {id}"), "excluded": false, "flags": [] }))
        .expect("an agent")
    };
    assert_eq!(new_agents("p", Some(vec![agent("1", "p")]), vec![agent("1", "p"), agent("2", "q")]), None);
    assert_eq!(new_agents("p", Some(vec![agent("1", "p")]), vec![agent("3", "p")]).as_deref(), Some("LIVE agents in this project: worker task 3"));
    assert_eq!(new_agents("p", None, vec![agent("2", "q")]).as_deref(), Some("LIVE agents: 1 on this machine, none in this project"));
}
