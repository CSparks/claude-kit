//! Reads, in the background, what a live session's next prompt reads first, so that no prompt pays for it after a
//! service start. It runs no check and writes nothing but its own two files: it only fills the process's caches, each
//! of which is checked against its file's time and size, so an event answers the same with it, without it and beside it.
//!
//! A service that starts reads ahead for the sessions the one before it saw within the hour; a session this process has
//! not seen is read ahead at its first event. While it runs it asks git again, once their refs have moved, about a live
//! session's repos and about the kit checkout's committed capability table.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use hook_core::{Call, Event};
use kit_base::jspath::{self, Style};
use kit_base::{paths, Clock, Env};
use kit_store::unbounded::resolve_store_root;
use serde_json::{json, Map, Value};

/// The sessions seen, for the next service.
pub const SESSIONS: &str = "live-sessions.json";
/// One line for each session read ahead: when it ended and how long it took.
pub const LOG: &str = "read-ahead.jsonl";

/// A session without an event for this long is not read ahead for.
const LIVE_FOR_MS: i64 = 60 * 60 * 1000;
/// How old a kept sighting may grow before the file is written again.
const NOTED_AGAIN_MS: i64 = 5 * 60 * 1000;
/// How often the refs of the live sessions' repos are looked at.
const REFS_LOOK_MS: i64 = 5 * 1000;

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    transcript: String,
    cwd: String,
    at: i64,
}

struct State {
    dir: String,
    kit_root: String,
    env: Env,
    seen: Mutex<BTreeMap<String, Seen>>,
    read: Mutex<HashSet<String>>,
    looked_at: AtomicI64,
    looking: AtomicBool,
}

/// Off until [`Ahead::on`]: a process that answers one event reads nothing ahead.
#[derive(Default)]
pub struct Ahead(Option<Arc<State>>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn beside(dir: &str, name: &str) -> String {
    jspath::join(Style::native(), &[dir, name])
}

fn kept(dir: &str) -> BTreeMap<String, Seen> {
    let text = fs::read_to_string(beside(dir, SESSIONS)).unwrap_or_default();
    let all: Map<String, Value> = serde_json::from_str(&text).unwrap_or_default();
    let field = |one: &Value, name: &str| one[name].as_str().unwrap_or("").to_string();
    all.into_iter().map(|(id, one)| (id, Seen { transcript: field(&one, "transcript"), cwd: field(&one, "cwd"), at: one["at"].as_i64().unwrap_or(0) })).collect()
}

impl State {
    /// A write that fails only costs the next service its head start.
    fn keep(&self, seen: &BTreeMap<String, Seen>) {
        let all: Map<String, Value> = seen.iter().map(|(id, one)| (id.clone(), json!({ "transcript": one.transcript, "cwd": one.cwd, "at": one.at }))).collect();
        let file = beside(&self.dir, SESSIONS);
        let part = format!("{file}.{}", std::process::id());
        if fs::write(&part, Value::Object(all).to_string()).is_ok() && fs::rename(&part, &file).is_err() {
            let _ = fs::remove_file(&part);
        }
    }

    fn read_for(&self, session: &str, seen: &Seen, env: &Env) {
        let started = Instant::now();
        hook_landed_notice::read_ahead(&seen.transcript);
        hook_riders::read_ahead(env, &self.kit_root, Clock::system().now_ms);
        // No store is an excluded tree or nothing configured: the hooks do nothing there.
        if resolve_store_root(&seen.cwd, env).is_some() {
            let root = paths::git_root(&seen.cwd, env);
            hook_landed_notice::warm(&root, env);
            hook_handback_directive::read_ahead(&root, session, env, &self.kit_root, Clock::system().now_ms);
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        // One write each, so two sessions read at once do not share a line.
        let line = format!("{}\n", json!({ "at": Clock::system().now_ms, "session": session, "ms": ms, "pid": std::process::id() }));
        let written = OpenOptions::new().append(true).create(true).open(beside(&self.dir, LOG));
        let _ = written.and_then(|mut file| file.write_all(line.as_bytes()));
    }
}

/// One thread reads the sessions in turn. A thread that cannot start leaves each prompt to do its own reading.
fn spawn(state: Arc<State>, sessions: Vec<(String, Seen)>, env: Env) {
    let _ = thread::Builder::new().name("read-ahead".into()).spawn(move || {
        for (session, seen) in sessions {
            state.read_for(&session, &seen, &env.for_event());
        }
    });
}

impl Ahead {
    /// `dir` holds the service's files.
    pub fn on(dir: &str, kit_root: &str, env: &Env) -> Ahead {
        let seen = Mutex::new(kept(dir));
        let (read, looked_at, looking) = Default::default();
        Ahead(Some(Arc::new(State { dir: dir.to_string(), kit_root: kit_root.to_string(), env: env.clone(), seen, read, looked_at, looking })))
    }

    /// Asks git again, in the background, about the repos of the live sessions whose refs have moved. One look runs at
    /// a time, and the one started is returned.
    pub fn look(&self, now_ms: i64) -> Option<JoinHandle<()>> {
        let state = self.0.as_ref()?;
        if now_ms - state.looked_at.load(Ordering::Relaxed) < REFS_LOOK_MS || state.looking.swap(true, Ordering::Relaxed) {
            return None;
        }
        state.looked_at.store(now_ms, Ordering::Relaxed);
        let folders: BTreeSet<String> = lock(&state.seen).values().filter(|one| now_ms - one.at < LIVE_FOR_MS).map(|one| one.cwd.clone()).collect();
        let held = Arc::clone(state);
        let spawned = thread::Builder::new().name("refs-look".into()).spawn(move || {
            let env = held.env.for_event();
            let roots: BTreeSet<String> = folders.iter().filter(|cwd| resolve_store_root(cwd, &env).is_some()).map(|cwd| paths::git_root(cwd, &env)).collect();
            for root in roots {
                hook_landed_notice::warm(&root, &env.for_event());
            }
            // Asks git only when the kit checkout's commit moved since the table was last read.
            hook_riders::read_ahead(&env.for_event(), &held.kit_root, now_ms);
            held.looking.store(false, Ordering::Relaxed);
        });
        if spawned.is_err() {
            state.looking.store(false, Ordering::Relaxed);
        }
        spawned.ok()
    }

    /// Reads ahead for the sessions kept from before that are still live.
    pub fn start(&self, now_ms: i64) {
        let Some(state) = &self.0 else { return };
        let live: Vec<(String, Seen)> = lock(&state.seen).iter().filter(|(_, one)| now_ms - one.at < LIVE_FOR_MS).map(|(id, one)| (id.clone(), one.clone())).collect();
        lock(&state.read).extend(live.iter().map(|(id, _)| id.clone()));
        spawn(Arc::clone(state), live, state.env.clone());
    }

    /// Takes note of the event's session. A prompt that is itself a session's first event reads for itself.
    pub fn saw(&self, call: &Call) {
        let Some(state) = &self.0 else { return };
        let session = call.payload.session_id();
        let transcript = call.payload.value()["transcript_path"].as_str().unwrap_or("");
        if session.is_empty() || transcript.is_empty() {
            return;
        }
        let one = {
            let mut seen = lock(&state.seen);
            let held = seen.get(session);
            // A subagent's folder is not the session's.
            let cwd = match held {
                Some(held) if !call.agent().is_empty() => held.cwd.clone(),
                _ => call.cwd.clone(),
            };
            let one = Seen { transcript: transcript.to_string(), cwd, at: call.clock.now_ms };
            let stale = held.is_none_or(|held| held.transcript != one.transcript || held.cwd != one.cwd || one.at - held.at >= NOTED_AGAIN_MS);
            if stale {
                seen.retain(|_, held| one.at - held.at < LIVE_FOR_MS);
                seen.insert(session.to_string(), one.clone());
                state.keep(&seen);
            }
            one
        };
        if lock(&state.read).insert(session.to_string()) && call.event() != Event::UserPromptSubmit {
            spawn(Arc::clone(state), vec![(session.to_string(), one)], call.env.clone());
        }
    }
}
