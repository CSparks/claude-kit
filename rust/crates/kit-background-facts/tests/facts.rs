use std::sync::{Mutex, PoisonError};

use kit_background_facts::{Facts, Job, Kind, Known};
use kit_base::Env;

const KIND: Kind = Kind { name: "test-fact", stale_after_ms: 1_000, limit_ms: 5_000 };
const NOW: i64 = 1_000_000;

/// A state folder of its own, removed at the end.
struct State(std::path::PathBuf);

impl State {
    fn new(name: &str) -> State {
        let dir = std::env::temp_dir().join(format!("kit-facts-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        State(dir)
    }

    fn env(&self) -> Env {
        let path = self.0.to_string_lossy();
        Env::from_pairs([("CLAUDE_KIT_TURN_STATE", path.as_ref())])
    }
}

impl Drop for State {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn inline(job: Job) {
    job.run();
}

fn value(known: Option<Known>) -> Option<String> {
    known.map(|k| k.value)
}

#[test]
fn the_first_ask_has_no_answer_and_a_later_one_has_it() {
    let state = State::new("first");
    let facts = Facts::starting_with(inline);
    let env = state.env();
    assert_eq!(facts.ask(&KIND, "/repo", &env, NOW, |run| Some(format!("of {}", run.repo))), None);
    let known = facts.ask(&KIND, "/repo", &env, NOW + 500, |_| panic!("still fresh")).unwrap();
    assert_eq!(known, Known { value: "of /repo".into(), at_ms: NOW });
    assert_eq!(known.checked(NOW + 12 * 60_000), "checked 12 minutes ago");
    assert_eq!(facts.ask(&KIND, "/other", &env, NOW, |_| None), None, "each repo has its own");
}

#[test]
fn a_stale_answer_is_given_at_once_while_a_new_one_is_taken() {
    let state = State::new("stale");
    let facts = Facts::starting_with(inline);
    let env = state.env();
    facts.ask(&KIND, "/repo", &env, NOW, |_| Some("old".into()));
    assert_eq!(value(facts.ask(&KIND, "/repo", &env, NOW + 2_000, |_| Some("new".into()))), Some("old".into()));
    assert_eq!(value(facts.ask(&KIND, "/repo", &env, NOW + 2_100, |_| None)), Some("new".into()));
}

#[test]
fn a_restarted_process_has_the_answer_from_disk() {
    let state = State::new("restart");
    let env = state.env();
    Facts::starting_with(inline).ask(&KIND, "/repo", &env, NOW, |_| Some("kept".into()));
    let restarted = Facts::starting_with(inline);
    assert_eq!(value(restarted.ask(&KIND, "/repo", &env, NOW + 10, |_| panic!("still fresh"))), Some("kept".into()));
}

static HELD: Mutex<Vec<Job>> = Mutex::new(Vec::new());

fn hold(job: Job) {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).push(job);
}

fn held() -> usize {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).len()
}

#[test]
fn one_run_at_a_time_for_the_machine_and_a_dead_one_expires() {
    let state = State::new("claim");
    let env = state.env();
    let (one, two) = (Facts::starting_with(hold), Facts::starting_with(hold));
    assert_eq!(one.ask(&KIND, "/repo", &env, NOW, |_| Some("x".into())), None);
    assert_eq!(two.ask(&KIND, "/repo", &env, NOW + 100, |_| Some("x".into())), None);
    assert_eq!(one.ask(&KIND, "/repo", &env, NOW + 200, |_| Some("x".into())), None);
    assert_eq!(held(), 1);
    two.ask(&KIND, "/repo", &env, NOW + 6_000, |_| Some("late".into()));
    assert_eq!(held(), 2, "past its limit the first run's claim frees the fact");
    HELD.lock().unwrap_or_else(PoisonError::into_inner).drain(..).for_each(Job::run);
    assert_eq!(value(two.ask(&KIND, "/repo", &env, NOW + 6_100, |_| None)), Some("late".into()));
    assert!(!std::fs::read_dir(state.0.join("facts")).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().ends_with(".claim")));
}

#[test]
fn a_run_that_failed_is_not_started_again_at_once() {
    let state = State::new("failed");
    let facts = Facts::starting_with(inline);
    let env = state.env();
    facts.ask(&KIND, "/repo", &env, NOW, |_| None);
    facts.ask(&KIND, "/repo", &env, NOW + 500, |_| panic!("too soon"));
    facts.ask(&KIND, "/repo", &env, NOW + 1_500, |_| Some("ok".into()));
    assert_eq!(value(facts.ask(&KIND, "/repo", &env, NOW + 1_600, |_| None)), Some("ok".into()));
}
