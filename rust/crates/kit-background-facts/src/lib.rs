//! Slow facts about a repo, worked out off every caller's path. `ask` gives the last answer at once, with the time it
//! was taken, and never waits. An answer older than the fact's limit, or none, puts one run in line (see [`line`]): one
//! at a time per fact for the whole machine. The answer is kept on disk, so a restarted service has it.
//!
//! ```ignore
//! const DRIFT: Kind = Kind { name: "framework-drift", stale_after_ms: 300_000, limit_ms: 60_000 };
//! let known = kit_background_facts::ask(&DRIFT, repo, &call.env, call.clock.now_ms, |run| census(&run.repo, &run.env, run.now_ms));
//! ```
//!
//! A caller that told a session an old answer can have it hear what the next one adds: [`Facts::follow`], [`news`]. One
//! that says what is found as it is, whenever that is, asks with [`Facts::tell`].
//!
//! No program started with `Run::env` outlives the run's limit; work that does more than start programs looks at
//! `Run::left_ms` itself. A run that gives `None` leaves the last answer standing.

use std::collections::HashMap;
use std::fs::File;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kit_base::private_dir::{open_to_lock, private_dir, read_private, write_replacing};
use kit_base::quiet_work::git_looks_one_by_one;
use kit_base::stat_cache::path_key;
use kit_base::Env;
use serde_json::{json, Value};

pub mod line;
mod news;

use news::BySession;
pub use news::{news, pending, unsaid};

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

impl Kind {
    fn is_fresh(&self, known: &Known, now_ms: i64) -> bool {
        now_ms - known.at_ms <= self.stale_after_ms
    }
}

/// The last answer, and when its run began.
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
    /// The asker's environment, with a program count of its own and the run's limit on every program.
    pub env: Env,
    /// The asker's clock, moved on by the time the run waited in line.
    pub now_ms: i64,
    deadline: Instant,
}

impl Run {
    /// The time left of the run's limit, 0 when it is over.
    pub fn left_ms(&self) -> u64 {
        u64::try_from(self.deadline.saturating_duration_since(Instant::now()).as_millis()).unwrap_or(0)
    }
}

/// A run that is due, holding the fact's claim until it is dropped.
pub struct Job {
    work: Box<dyn FnOnce() + Send>,
    /// The folder of the facts.
    dir: String,
    limit: Duration,
}

impl Job {
    pub fn run(self) {
        (self.work)()
    }
}

#[derive(Default)]
struct State {
    known: Option<Known>,
    /// When a run was last put in line, so a failing one is not started again at once.
    tried_ms: Option<i64>,
}

type States = Arc<Mutex<HashMap<String, State>>>;

fn lock(states: &States) -> MutexGuard<'_, HashMap<String, State>> {
    states.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The fact, held from the moment its run waits in line. `None` when another run holds it, in this process or another;
/// the lock of a process that died is free.
fn claim(file: &str) -> Option<File> {
    open_to_lock(file).filter(|claim| claim.try_lock().is_ok())
}

fn name_of(kind: &Kind, repo: &str) -> String {
    format!("{}-{}", kind.name, path_key(repo))
}

/// What a fact is kept under, `None` when no folder can hold it.
fn key_of(kind: &Kind, repo: &str, env: &Env) -> Option<String> {
    let dir = private_dir(FOLDER, env);
    (!dir.is_empty()).then(|| format!("{dir}/{}", name_of(kind, repo)))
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

/// The facts one process has seen. Hooks use [`ask`]; a test makes its own with the start it wants.
pub struct Facts {
    states: LazyLock<States>,
    followed: LazyLock<Mutex<BySession>>,
    start: fn(Job),
}

/// The facts of this process.
pub static SHARED: Facts = Facts::starting_with(line::wait_in_line);

/// [`Facts::ask`] on the facts of this process.
pub fn ask(kind: &Kind, repo: &str, env: &Env, now_ms: i64, work: impl FnOnce(&Run) -> Option<String> + Send + 'static) -> Option<Known> {
    SHARED.ask(kind, repo, env, now_ms, work)
}

impl Facts {
    pub const fn starting_with(start: fn(Job)) -> Facts {
        Facts { states: LazyLock::new(States::default), followed: LazyLock::new(Mutex::default), start }
    }

    /// The last answer for `repo` ("" for a fact of the whole machine), `None` when there is none yet. Never waits for a
    /// run.
    pub fn ask(
        &self,
        kind: &Kind,
        repo: &str,
        env: &Env,
        now_ms: i64,
        work: impl FnOnce(&Run) -> Option<String> + Send + 'static,
    ) -> Option<Known> {
        let dir = private_dir(FOLDER, env);
        let name = name_of(kind, repo);
        let key = format!("{dir}/{name}");
        let fresh = |known: &Option<Known>| known.as_ref().is_some_and(|known| kind.is_fresh(known, now_ms));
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
            let tried_lately = state.tried_ms.is_some_and(|at| (0..=kind.stale_after_ms).contains(&(now_ms - at)));
            if fresh(&state.known) || tried_lately {
                return state.known.clone();
            }
        }
        let Some(claim) = claim(&format!("{key}.claim")) else { return known };
        lock(&self.states).entry(key.clone()).or_default().tried_ms = Some(now_ms);
        let states = Arc::clone(&self.states);
        let mut env = env.counted_apart();
        git_looks_one_by_one(&mut env);
        let repo = repo.to_string();
        let limit = Duration::from_millis(kind.limit_ms);
        let asked = Instant::now();
        let folder = dir.clone();
        let work = move || {
            let _claim = claim;
            let begun = Instant::now();
            let waited = i64::try_from((begun - asked).as_millis()).unwrap_or(0);
            let deadline = begun + limit;
            let run = Run { repo, env: env.ending_by(deadline), now_ms: now_ms + waited, deadline };
            let Some(value) = work(&run) else { return };
            let answer = Known { value, at_ms: run.now_ms };
            // An answer that cannot be written still serves this process.
            let _ = write_replacing(&dir, &name, &json!({ "at": answer.at_ms, "value": answer.value }).to_string());
            let mut states = lock(&states);
            let state = states.entry(key).or_default();
            state.known = newer(state.known.take(), Some(answer));
        };
        (self.start)(Job { work: Box::new(work), dir: folder, limit });
        known
    }
}
