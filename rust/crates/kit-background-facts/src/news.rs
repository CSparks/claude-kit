//! What a session was told from an old answer, or not at all, and hears once when a newer answer is there.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, MutexGuard, PoisonError};

use kit_base::Env;
use regex::Regex;

use crate::{key_of, line, lock, Facts, Kind, Known, Run, SHARED};

/// An answer that takes longer is no news of the start any more.
const FOLLOWED_MS: i64 = 60 * 60 * 1000;

/// What to say of the newer answer, nothing when it holds nothing new.
type Say = Box<dyn FnOnce(&Known) -> Vec<String> + Send>;

pub(crate) struct Followed {
    key: String,
    since_ms: i64,
    /// The time of the answer the session was told, `None` when there was none.
    told_ms: Option<i64>,
    say: Say,
}

pub(crate) type BySession = HashMap<String, Vec<Followed>>;

/// An age in a line changes with every run and is no news.
static AGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]+ ?(?:m|min|minutes?|h|hours?|d|days?)(?-u:\b)").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

/// The lines of an answer that were not in the one told before.
pub fn unsaid(told: &[String], now: &[String]) -> Vec<String> {
    let bare = |line: &String| AGE.replace_all(line, "").into_owned();
    let told: HashSet<String> = told.iter().map(bare).collect();
    now.iter().filter(|line| !line.trim().is_empty() && !told.contains(&bare(line))).cloned().collect()
}

/// What a start prints for a fact with no answer yet.
pub fn pending(what: &str) -> String {
    let why = if line::is_open() { "yet (a check is under way; a later event of this session says what it finds)" } else { "(no hook service runs, so nothing checks it)" };
    format!("--- {what}: not checked {why} ---")
}

/// [`Facts::news`] of the facts of this process.
pub fn news(session: &str, now_ms: i64) -> Vec<String> {
    SHARED.news(session, now_ms)
}

impl Facts {
    fn followed(&self) -> MutexGuard<'_, BySession> {
        self.followed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has `news` give the session what `say` makes of the next answer to a fact it was `told` an old answer of. A fresh
    /// one needs no follow-up.
    pub fn follow(&self, [session, repo]: [&str; 2], kind: &Kind, env: &Env, now_ms: i64, told: Option<&Known>, say: impl FnOnce(&Known) -> Vec<String> + Send + 'static) {
        if session.is_empty() || told.is_some_and(|told| kind.is_fresh(told, now_ms)) {
            return;
        }
        let Some(key) = key_of(kind, repo, env) else { return };
        let mut followed = self.followed();
        followed.retain(|_, all| {
            all.retain(|one| now_ms - one.since_ms <= FOLLOWED_MS);
            !all.is_empty()
        });
        let own = followed.entry(session.to_string()).or_default();
        own.retain(|one| one.key != key);
        own.push(Followed { key, since_ms: now_ms, told_ms: told.map(|told| told.at_ms), say: Box::new(say) });
    }

    /// The lines of text a run finds, for a caller to whom an old answer is of no use: a fresh one at once, else none, and
    /// the session has the next answer from `news`.
    pub fn tell(&self, kind: &Kind, [session, repo]: [&str; 2], env: &Env, now_ms: i64, work: impl FnOnce(&Run) -> Option<String> + Send + 'static) -> Vec<String> {
        let known = self.ask(kind, repo, env, now_ms, work);
        let lines = |known: &Known| known.value.lines().map(str::to_string).collect();
        self.follow([session, repo], kind, env, now_ms, known.as_ref(), lines);
        known.filter(|known| kind.is_fresh(known, now_ms)).as_ref().map(lines).unwrap_or_default()
    }

    /// What the answers that came since say that is new to the session. Each is given once.
    pub fn news(&self, session: &str, now_ms: i64) -> Vec<String> {
        let mut due = Vec::new();
        {
            let mut followed = self.followed();
            let Some(own) = followed.get_mut(session) else { return Vec::new() };
            let states = lock(&self.states);
            for one in std::mem::take(own) {
                let newer = states.get(&one.key).and_then(|state| state.known.as_ref()).filter(|known| one.told_ms.is_none_or(|told| known.at_ms > told));
                match newer {
                    Some(known) => due.push((one.say, known.clone())),
                    None if now_ms - one.since_ms <= FOLLOWED_MS => own.push(one),
                    None => {}
                }
            }
            if own.is_empty() {
                followed.remove(session);
            }
        }
        due.into_iter().flat_map(|(say, known)| say(&known)).collect()
    }
}
