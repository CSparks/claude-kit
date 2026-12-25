//! Keeps the work-item database level with the store files, whoever writes them. The hook service calls [`start`] once.
//!
//! The operating system's notices name the changed files; a burst is gathered and the JavaScript hydrate reads those
//! files only. The one full comparison (the hydrate with no file list) runs off the request path when the watcher
//! starts, when notices were lost, when a project is registered or moved and when the database file appears anew.

mod os;
mod sources;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_base::Env;
use kit_store::cache::{self, pending};

use sources::{Seen, Sources};

/// A burst is over when nothing has arrived for this long, and is read after `BURST_LIMIT_MS` regardless.
const QUIET_MS: u64 = 150;
const BURST_LIMIT_MS: u64 = 1_000;
/// A refresh that failed (a lock held past the wait) is tried once more after this, then with the next change.
const RETRY_MS: u64 = 5_000;
const HYDRATE_LIMIT_MS: u64 = 120_000;
const FAILED_MARK: &str = "refresh-failed";

enum Job {
    File(String),
    All,
}

/// A running watcher.
#[derive(Clone)]
pub struct Watch {
    runs: Arc<AtomicUsize>,
}

impl Watch {
    /// How many times node has been started to refresh the database.
    pub fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }
}

/// Watches the store folders of the registered projects, the registry and the database folder, warms the reader and
/// compares everything once. Returns at once.
pub fn start(env: &Env, kit_root: &str) -> Watch {
    let watch = Watch { runs: Arc::default() };
    let (send, receive) = mpsc::channel();
    let intake = Arc::new(Intake { refreshing: AtomicBool::new(false), env: env.clone(), kit_root: kit_root.to_string(), sources: Mutex::default(), jobs: send });
    intake.queue(Job::All);
    let _ = cache::warm(env);
    let (env, kit_root, runs) = (env.clone(), kit_root.to_string(), watch.runs.clone());
    let _ = std::thread::Builder::new().name("cache-refresh".into()).spawn(move || {
        intake.watch_all();
        work(&env, &kit_root, &receive, &runs, &intake.refreshing);
    });
    watch
}

struct Intake {
    /// A refresh is running, so a failure mark that appears is its own.
    refreshing: AtomicBool,
    env: Env,
    kit_root: String,
    sources: Mutex<Sources>,
    jobs: Sender<Job>,
}

impl Intake {
    fn queue(&self, job: Job) {
        pending::noticed(1);
        if self.jobs.send(job).is_err() {
            pending::done(1);
        }
    }

    /// Adds a watch on every folder not yet watched; true when a project's store appeared.
    fn watch_all(self: &Arc<Self>) -> bool {
        let db = cache::db_path(&self.env);
        let db_dir = jspath::dirname(Style::native(), &db);
        let _ = std::fs::create_dir_all(&db_dir);
        let registry = kit_store::registry::registry_path(&self.env);
        let mut sources = self.sources.lock().unwrap_or_else(PoisonError::into_inner);
        let added = sources.load(&self.env, &self.kit_root);
        let mut flat = vec![jspath::dirname(Style::native(), &registry), db_dir];
        flat.dedup();
        for (dir, recursive) in flat.into_iter().map(|d| (d, false)).chain(added.iter().map(|d| (d.clone(), true))) {
            if !sources.watched.insert((dir.clone(), recursive)) {
                continue;
            }
            let intake = self.clone();
            os::watch(Path::new(&dir), recursive, Arc::new(move |notice| intake.take(notice)));
        }
        !added.is_empty()
    }

    fn take(self: &Arc<Self>, notice: os::Notice) {
        let os::Notice::Changed { path, appeared } = notice else { return self.queue(Job::All) };
        let path = path.to_string_lossy().into_owned();
        let seen = self.sources.lock().unwrap_or_else(PoisonError::into_inner).classify(&self.env, &path, appeared);
        match seen {
            Seen::Item(file) => self.queue(Job::File(file)),
            Seen::Failed if self.refreshing.load(Ordering::SeqCst) => {}
            Seen::Failed | Seen::Everything => self.queue(Job::All),
            Seen::Registry => {
                if self.watch_all() {
                    self.queue(Job::All);
                }
            }
            Seen::Nothing => {}
        }
    }
}

/// One refresh per burst, for as long as the process lives.
fn work(env: &Env, kit_root: &str, jobs: &Receiver<Job>, runs: &AtomicUsize, refreshing: &AtomicBool) {
    let mut files = BTreeSet::new();
    let (mut all, mut retried) = (false, false);
    loop {
        let waiting = all || !files.is_empty();
        let first = match waiting && !retried {
            true => jobs.recv_timeout(Duration::from_millis(RETRY_MS)),
            false => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let mut taken = 0;
        let mut add = |job: Job, files: &mut BTreeSet<String>, all: &mut bool| {
            taken += 1;
            match job {
                Job::File(file) => {
                    files.insert(file);
                }
                Job::All => *all = true,
            }
        };
        match first {
            Ok(job) => {
                retried = false;
                add(job, &mut files, &mut all);
                let until = Instant::now() + Duration::from_millis(BURST_LIMIT_MS);
                while Instant::now() < until {
                    let Ok(job) = jobs.recv_timeout(Duration::from_millis(QUIET_MS)) else { break };
                    add(job, &mut files, &mut all);
                }
            }
            Err(RecvTimeoutError::Timeout) => retried = true,
            Err(RecvTimeoutError::Disconnected) => return,
        }
        runs.fetch_add(1, Ordering::SeqCst);
        let closed = cache::refreshing(env);
        refreshing.store(true, Ordering::SeqCst);
        let read = hydrate(env, kit_root, (!all).then_some(&files));
        refreshing.store(false, Ordering::SeqCst);
        drop(closed);
        if read {
            files.clear();
            all = false;
        }
        pending::done(taken);
    }
}

/// `node scripts/hydrate-db.mjs`, with `--files` and the list on standard input when the changed files are known.
fn hydrate(env: &Env, kit_root: &str, files: Option<&BTreeSet<String>>) -> bool {
    let script = jspath::join(Style::native(), &[kit_root, "scripts", "hydrate-db.mjs"]);
    let db = cache::db_path(env);
    let list = files.map(|files| files.iter().map(String::as_str).collect::<Vec<_>>().join("\n"));
    let mut args = vec![script.as_str(), "--db", db.as_str()];
    if list.is_some() {
        args.push("--files");
    }
    let ran = run_program(&Program {
        program: "node",
        args: &args,
        cwd: kit_root,
        env,
        stdin: list.as_deref().map(str::as_bytes),
        limit_ms: Some(HYDRATE_LIMIT_MS),
    });
    // The mark of a failure is this refresh's own, or one this refresh has just answered.
    let _ = std::fs::remove_file(jspath::join(Style::native(), &[&jspath::dirname(Style::native(), &db), FAILED_MARK]));
    ran.succeeded()
}
