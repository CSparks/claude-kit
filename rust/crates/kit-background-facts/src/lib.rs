//! Slow facts about a repo, worked out off every caller's path. `ask` gives the last answer at once, with the time it
//! was taken, and never waits. An answer older than the fact's limit, or none, starts one run on a thread of its own:
//! one at a time per fact for the whole machine. The answer is kept on disk, so a restarted service has it.
//!
//! ```ignore
//! const DRIFT: Kind = Kind { name: "framework-drift", stale_after_ms: 300_000, limit_ms: 60_000 };
//! let known = kit_background_facts::ask(&DRIFT, repo, &call.env, call.clock.now_ms, |run| census(&run.repo, &run.env, run.left_ms()));
//! ```
//!
//! The work gets a deadline it hands to the programs it starts (`Run::left_ms`): a run cannot be stopped from outside,
//! and past its limit another may start. A run that gives `None` leaves the last answer standing.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kit_base::private_dir::{private_dir, read_private, write_exclusive, write_replacing};
use kit_base::stat_cache::path_key;
use kit_base::Env;
use serde_json::{json, Value};

const FOLDER: &str = "facts";
const MS_PER_MIN: i64 = 60_000;
const MIN_PER_HOUR: i64 = 60;
const HOURS_PER_DAY: i64 = 24;

/// What a fact is: how old its answer may be and how long one run may take.
pub struct Kind {
    pub name: &'static str,
    pub stale_after_ms: i64,
    pub limit_ms: u64,
}

/// The last answer, and the caller's clock when its run began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub value: String,
    pub at_ms: i64,
}

impl Known {
    /// "checked 12 minutes ago".
    pub fn checked(&self, now_ms: i64) -> String {
        let minutes = (now_ms - self.at_ms).max(0) / MS_PER_MIN;
        let (count, unit) = match minutes {
            0 => return "checked under a minute ago".to_string(),
            m if m < MIN_PER_HOUR => (m, "minute"),
            m if m < MIN_PER_HOUR * HOURS_PER_DAY => (m / MIN_PER_HOUR, "hour"),
            m => (m / (MIN_PER_HOUR * HOURS_PER_DAY), "day"),
        };
        format!("checked {count} {unit}{} ago", if count == 1 { "" } else { "s" })
    }
}

/// What the work of one run is given.
pub struct Run {
    pub repo: String,
    /// The asker's environment, with a program count of its own.
    pub env: Env,
    deadline: Instant,
}

impl Run {
    /// The time left of the run's limit, 0 when it is over.
    pub fn left_ms(&self) -> u64 {
        u64::try_from(self.deadline.saturating_duration_since(Instant::now()).as_millis()).unwrap_or(0)
    }
}

/// A run that is due, holding the fact's claim until it is dropped.
pub struct Job(Box<dyn FnOnce() + Send>);

impl Job {
    pub fn run(self) {
        (self.0)()
    }
}

#[derive(Default)]
struct State {
    known: Option<Known>,
    /// When a run was last started, so a failing one is not started again at once.
    tried_ms: Option<i64>,
}

type States = Arc<Mutex<HashMap<String, State>>>;

fn lock(states: &States) -> MutexGuard<'_, HashMap<String, State>> {
    states.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The claim file of one run; dropping it frees the fact.
struct Claim {
    file: String,
    stamp: String,
}

impl Claim {
    /// `None` when another run holds the fact. A claim older than the limit is a dead run's.
    fn take(file: String, now_ms: i64, limit_ms: u64) -> Option<Claim> {
        let stamp = format!("{now_ms} {}", std::process::id());
        if !write_exclusive(&file, &stamp) {
            let held_since = read_private(&file).split(' ').next().and_then(|at| at.parse::<i64>().ok());
            let limit = i64::try_from(limit_ms).unwrap_or(i64::MAX);
            if held_since.is_some_and(|at| now_ms.saturating_sub(at) <= limit) {
                return None;
            }
            // A claim that cannot be read or parsed frees the fact too.
            let _ = std::fs::remove_file(&file);
            if !write_exclusive(&file, &stamp) {
                return None;
            }
        }
        Some(Claim { file, stamp })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if read_private(&self.file) == self.stamp {
            // A claim left behind expires by its age.
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

fn read_answer(dir: &str, name: &str) -> Option<Known> {
    let saved: Value = serde_json::from_str(&read_private(&format!("{dir}/{name}"))).ok()?;
    Some(Known { value: saved.get("value")?.as_str()?.to_string(), at_ms: saved.get("at")?.as_i64()? })
}

fn newer(a: Option<Known>, b: Option<Known>) -> Option<Known> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.at_ms > a.at_ms { b } else { a }),
        (a, b) => a.or(b),
    }
}

fn on_a_thread(job: Job) {
    // A thread that cannot start drops the job, which frees the claim.
    let _ = std::thread::Builder::new().name("background-fact".into()).spawn(move || job.run());
}

/// The facts one process has seen. Hooks use [`ask`]; a test makes its own with the start it wants.
pub struct Facts {
    states: LazyLock<States>,
    start: fn(Job),
}

/// The facts of this process.
pub static SHARED: Facts = Facts::starting_with(on_a_thread);

/// [`Facts::ask`] on the facts of this process.
pub fn ask(kind: &Kind, repo: &str, env: &Env, now_ms: i64, work: impl FnOnce(&Run) -> Option<String> + Send + 'static) -> Option<Known> {
    SHARED.ask(kind, repo, env, now_ms, work)
}

impl Facts {
    pub const fn starting_with(start: fn(Job)) -> Facts {
        Facts { states: LazyLock::new(States::default), start }
    }

    /// The last answer for `repo` ("" for a fact of the whole machine), `None` when there is none yet. Never waits for a
    /// run. `now_ms` stamps the answer of a run started here.
    pub fn ask(
        &self,
        kind: &Kind,
        repo: &str,
        env: &Env,
        now_ms: i64,
        work: impl FnOnce(&Run) -> Option<String> + Send + 'static,
    ) -> Option<Known> {
        let dir = private_dir(FOLDER, env);
        let name = format!("{}-{}", kind.name, path_key(repo));
        let key = format!("{dir}/{name}");
        let fresh = |known: &Option<Known>| known.as_ref().is_some_and(|k| now_ms - k.at_ms <= kind.stale_after_ms);
        let mut known = lock(&self.states).get(&key).and_then(|state| state.known.clone());
        if fresh(&known) || dir.is_empty() {
            return known;
        }
        // Another process, or this one before a restart, may have a newer answer.
        known = newer(known, read_answer(&dir, &name));
        {
            let mut states = lock(&self.states);
            let state = states.entry(key.clone()).or_default();
            state.known = newer(state.known.take(), known.clone());
            let tried_lately = state.tried_ms.is_some_and(|at| now_ms - at <= kind.stale_after_ms);
            if fresh(&state.known) || tried_lately {
                return state.known.clone();
            }
        }
        let Some(claim) = Claim::take(format!("{key}.claim"), now_ms, kind.limit_ms) else { return known };
        lock(&self.states).entry(key.clone()).or_default().tried_ms = Some(now_ms);
        let states = Arc::clone(&self.states);
        let env = env.counted_apart();
        let repo = repo.to_string();
        let limit = Duration::from_millis(kind.limit_ms);
        (self.start)(Job(Box::new(move || {
            let _claim = claim;
            let run = Run { repo, env, deadline: Instant::now() + limit };
            let Some(value) = work(&run) else { return };
            // An answer that cannot be written still serves this process.
            let _ = write_replacing(&dir, &name, &json!({ "at": now_ms, "value": value }).to_string());
            let mut states = lock(&states);
            let state = states.entry(key).or_default();
            state.known = newer(state.known.take(), Some(Known { value, at_ms: now_ms }));
        })));
        known
    }
}
