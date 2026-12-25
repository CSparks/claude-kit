//! Keeps the work-item database level with the store files, whoever writes them. The hook service calls [`start`] once.
//!
//! The operating system's notices name the changed files; a burst is gathered and the JavaScript hydrate reads those
//! files only. The one full comparison ([`compare`]) runs off the request path when the watcher starts, when notices were
//! lost, when a store folder is new or another one and when the database file appears anew. Queries are kept out only
//! while the hydrate runs.

mod compare;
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

use sources::{Folders, Seen, Sources};

/// A burst is over when nothing has arrived for this long, and is read after `BURST_LIMIT_MS` regardless.
const QUIET_MS: u64 = 150;
const BURST_LIMIT_MS: u64 = 1_000;
/// A refresh that failed (a lock held past the wait) is tried again after this, then after twice as long each time.
const RETRY_MS: u64 = 5_000;
const LONGEST_RETRY_MS: u64 = 60_000;
/// How often the folders are held against the registry and the disk, and how soon again when one could not be watched.
const LOOK_MS: u64 = 10_000;
const LOOK_AGAIN_MS: u64 = 2_000;
const HYDRATE_LIMIT_MS: u64 = 120_000;
const FAILED_MARK: &str = "refresh-failed";

enum Job {
    File(String),
    All,
    /// The registry changed.
    Look,
    /// The watch of this folder ended.
    Ended(String),
}

impl Job {
    fn is_change(&self) -> bool {
        matches!(self, Job::File(_) | Job::All)
    }
}

/// A running watcher.
#[derive(Clone)]
pub struct Watch {
    runs: Arc<AtomicUsize>,
    stopped: Arc<AtomicBool>,
    filling: Arc<AtomicBool>,
}

impl Watch {
    /// Refreshes nothing from here on: another service does it.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }

    /// How many times node has been started to refresh the database.
    pub fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }
}

/// Watches the store folders of the registered projects, the registry and the database folder, warms the reader and
/// compares everything once. Returns at once.
pub fn start(env: &Env, kit_root: &str) -> Watch {
    let watch = Watch { runs: Arc::default(), stopped: Arc::default(), filling: Arc::default() };
    let (send, receive) = mpsc::channel();
    let intake = Arc::new(Intake { refreshing: AtomicBool::new(false), env: env.clone(), sources: Mutex::default(), jobs: send });
    intake.queue(Job::All);
    let _ = cache::warm(env);
    let worker = Worker { env: env.clone(), kit_root: kit_root.to_string(), watch: watch.clone(), intake, folders: Folders::default(), files: BTreeSet::new(), all: false };
    let _ = std::thread::Builder::new().name("cache-refresh".into()).spawn(move || worker.run(&receive));
    watch
}

/// What the watching threads do with a notice.
struct Intake {
    /// A refresh is running, so a failure mark that appears is its own.
    refreshing: AtomicBool,
    env: Env,
    /// As the last look found them. Held only to copy the pointer.
    sources: Mutex<Arc<Sources>>,
    jobs: Sender<Job>,
}

impl Intake {
    fn queue(&self, job: Job) {
        let changes = usize::from(job.is_change());
        pending::noticed(changes);
        if self.jobs.send(job).is_err() {
            pending::done(changes);
        }
    }

    fn sources(&self) -> Arc<Sources> {
        Arc::clone(&self.sources.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn take(&self, notice: os::Notice) {
        let (path, appeared) = match notice {
            os::Notice::Changed { path, appeared } => (path.to_string_lossy().into_owned(), appeared),
            os::Notice::Lost => return self.queue(Job::All),
            os::Notice::Ended(folder) => return self.queue(Job::Ended(folder.to_string_lossy().into_owned())),
        };
        match self.sources().classify(&self.env, &path, appeared) {
            Seen::Item(file) => self.queue(Job::File(file)),
            Seen::Failed if self.refreshing.load(Ordering::SeqCst) => {}
            Seen::Failed | Seen::Everything => self.queue(Job::All),
            Seen::Registry => self.queue(Job::Look),
            Seen::Nothing => {}
        }
    }
}

/// The one thread that looks at the folders and refreshes the database.
struct Worker {
    env: Env,
    kit_root: String,
    watch: Watch,
    intake: Arc<Intake>,
    folders: Folders,
    /// What the database does not hold yet.
    files: BTreeSet<String>,
    all: bool,
}

impl Worker {
    /// One refresh per burst, for as long as the process lives or until the watch is stopped.
    fn run(mut self, jobs: &Receiver<Job>) {
        let (mut next_look, mut retry_at) = (Instant::now(), None);
        let mut wait_ms = RETRY_MS;
        loop {
            let mut is_new = false;
            if Instant::now() >= next_look {
                is_new = self.look();
                next_look = Instant::now() + Duration::from_millis(if self.folders.is_complete() { LOOK_MS } else { LOOK_AGAIN_MS });
            }
            let until = retry_at.map_or(next_look, |at: Instant| at.min(next_look));
            let first = if is_new { Ok(Job::All) } else { jobs.recv_timeout(until.saturating_duration_since(Instant::now())) };
            if self.watch.stopped.load(Ordering::SeqCst) || matches!(first, Err(RecvTimeoutError::Disconnected)) {
                return;
            }
            let mut taken = usize::from(!is_new && first.as_ref().is_ok_and(Job::is_change));
            let came = first.is_ok();
            if let Ok(job) = first {
                next_look = self.add(job).then(Instant::now).unwrap_or(next_look);
                let limit = Instant::now() + Duration::from_millis(BURST_LIMIT_MS);
                while Instant::now() < limit {
                    let Ok(job) = jobs.recv_timeout(Duration::from_millis(QUIET_MS)) else { break };
                    taken += usize::from(job.is_change());
                    next_look = self.add(job).then(Instant::now).unwrap_or(next_look);
                }
            }
            let is_due = came || retry_at.is_some_and(|at| Instant::now() >= at);
            if is_due && (self.all || !self.files.is_empty()) {
                let failed = self.refresh();
                retry_at = failed.is_some().then(|| Instant::now() + Duration::from_millis(wait_ms));
                wait_ms = if failed.is_some() { (wait_ms * 2).min(LONGEST_RETRY_MS) } else { RETRY_MS };
                pending::failed(failed);
            }
            pending::done(taken);
        }
    }

    /// Takes a job in; true when it asks for a look at the folders.
    fn add(&mut self, job: Job) -> bool {
        match job {
            Job::File(file) => drop(self.files.insert(file)),
            Job::All => self.all = true,
            Job::Look => return true,
            // The ordinary look begins another watch, and at that rate also where each one ends at once.
            Job::Ended(folder) => self.folders.forget(&folder),
        }
        false
    }

    /// Watches every folder that is new, another one than before, or could not be watched last time. True when a store is
    /// among them, whose files no notice named.
    fn look(&mut self) -> bool {
        let db_dir = jspath::dirname(Style::native(), &cache::db_path(&self.env));
        let _ = std::fs::create_dir_all(&db_dir);
        let sources = Sources::load(&self.env, &self.kit_root, &self.intake.sources());
        let mut wanted = vec![(jspath::dirname(Style::native(), &kit_store::registry::registry_path(&self.env)), false), (db_dir, false)];
        wanted.dedup();
        wanted.extend(sources.folders().map(|folder| (folder, true)));
        *self.intake.sources.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(sources);
        self.folders.renew(wanted, |folder, recursive| {
            let intake = Arc::clone(&self.intake);
            os::watch(Path::new(folder), recursive, Arc::new(move |notice| intake.take(notice)))
        })
    }

    /// Reads what is due into the database; what stays due when it fails, and why it did.
    fn refresh(&mut self) -> Option<String> {
        self.watch.runs.fetch_add(1, Ordering::SeqCst);
        // A database that does not answer is compared, or built, by the hydrate itself.
        let mut is_listed = true;
        if self.all {
            // A changed config.yml may name another project.
            self.look();
            match compare::behind(&self.env, &self.intake.sources()) {
                Ok(behind) => self.files.extend(behind),
                Err(_) => is_listed = false,
            }
        }
        // With nothing to read it still runs: a database of another version is rebuilt.
        let closed = cache::refreshing(&self.env);
        self.intake.refreshing.store(true, Ordering::SeqCst);
        let failed = hydrate(&self.env, &self.kit_root, is_listed.then_some(&self.files));
        self.intake.refreshing.store(false, Ordering::SeqCst);
        drop(closed);
        if failed.is_none() {
            if self.all && cache::fronts_behind(&self.env) != Ok(false) {
                fill(&self.env, &self.kit_root, &self.watch.filling);
            }
            self.files.clear();
            self.all = false;
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Starts no program.
    #[test]
    fn a_folder_whose_watch_ended_is_watched_again_though_it_is_the_same_one() {
        let home = std::env::temp_dir().join(format!("kit-cache-ended-{}", std::process::id()));
        std::fs::create_dir_all(home.join("zz/.ai/tickets")).expect("a store");
        std::fs::write(home.join("registry.json"), format!("{{\"projects\":{{\"zz\":{:?}}}}}", home.join("zz"))).expect("registry");
        let text = |rel: &str| home.join(rel).to_string_lossy().into_owned();
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", text("registry.json").as_str()), ("CLAUDE_KIT_DB", text("cache/db.sqlite").as_str())]);
        let watch = Watch { runs: Arc::default(), stopped: Arc::default(), filling: Arc::default() };
        let (send, jobs) = mpsc::channel();
        let intake = Arc::new(Intake { refreshing: AtomicBool::new(false), env: env.clone(), sources: Mutex::default(), jobs: send });
        let mut worker = Worker { env, kit_root: text("kit"), watch, intake: Arc::clone(&intake), folders: Folders::default(), files: BTreeSet::new(), all: false };
        assert!(worker.look(), "a new store");
        assert!(!worker.look(), "the same one, still watched");
        let store = jspath::realpath(&text("zz/.ai")).expect("the store");
        intake.take(os::Notice::Ended(store.into()));
        // A look at once would go round without a pause when each new watch ends at once too.
        assert!(!worker.add(jobs.recv().expect("a job")), "it waits for the ordinary look");
        assert!(worker.look(), "watched again, and all of it compared");
        assert!(!worker.look());
        let _ = std::fs::remove_dir_all(&home);
    }
}

/// `node scripts/hydrate-fill.mjs`: reads what an older kit version sharing the database left out of the items it read. In
/// the background: it rebuilds nothing, so queries run meanwhile. One at a time; the next full comparison starts another.
fn fill(env: &Env, kit_root: &str, filling: &Arc<AtomicBool>) {
    if filling.swap(true, Ordering::SeqCst) {
        return;
    }
    let (env, kit_root, over) = (env.clone(), kit_root.to_string(), Arc::clone(filling));
    let started = std::thread::Builder::new().name("cache-fill".into()).spawn(move || {
        let script = jspath::join(Style::native(), &[&kit_root, "scripts", "hydrate-fill.mjs"]);
        let args = [script.as_str(), "--db", &cache::db_path(&env)];
        // Items not read by the end stay marked as such for every reader.
        run_program(&Program { program: "node", args: &args, cwd: &kit_root, env: &env, stdin: None, limit_ms: Some(HYDRATE_LIMIT_MS) });
        over.store(false, Ordering::SeqCst);
    });
    if started.is_err() {
        filling.store(false, Ordering::SeqCst);
    }
}

/// `node scripts/hydrate-db.mjs`, with `--files` and the list on standard input when the changed files are known. Gives why
/// it failed.
fn hydrate(env: &Env, kit_root: &str, files: Option<&BTreeSet<String>>) -> Option<String> {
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
    if ran.succeeded() {
        // The mark is one this refresh has just answered.
        let _ = std::fs::remove_file(jspath::join(Style::native(), &[&jspath::dirname(Style::native(), &db), FAILED_MARK]));
        return None;
    }
    let said = String::from_utf8_lossy(&ran.stderr);
    let last = said.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it gave no reason");
    Some(format!("its refresh failed: {}", last.trim()))
}
