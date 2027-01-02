//! The process that carries a run out: one command, its output in the record's file, its end in the record and in the log of
//! finished jobs. It outlives the call that started it.

use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use kit_base::clock::Clock as System;
use kit_base::guarded_delete::remove_folder_beneath;
use kit_base::runner::StartedTree;
use kit_base::start::hidden;
use kit_base::tree_stop::{in_own_group, StoppedTree};
use kit_base::{exec, process_table, Env};
use kit_broker::builds::build_run::shim_dir;
use kit_broker::builds::detached_run::runs_dir;
use kit_broker::builds::run_end;
use kit_broker::finished_log::{record_finished, Finished};
use kit_broker::slots::build_slot_store::HALF_WRITTEN_MS;
use kit_broker::slots::iso_time::iso_string;
use kit_store::writer_env::WRITER_ENV;
use regex::Regex;

use crate::describe::{CANCELLED, QUEUED_TIMEOUT, TIMEOUT};
use crate::folders::{built_folders, Queue};
use crate::limit::{note_waiting, waiting_since, Clock};
use crate::live::Live;
use crate::owner::Owner;
use crate::record::{join, waiting_dir, Record};
use crate::usage::{MOST_QUEUED_S, WINDOW_END_ENV};
use crate::{rebuilt, shell, stale_link};

const QUEUED_ENV: &str = "CLAUDE_KIT_RUN_QUEUED_FILE";
const WAITING_ENV: &str = "CLAUDE_KIT_RUN_WAITING_DIR";
const MOST_WAIT_ENV: &str = "CLAUDE_KIT_BUILD_MAX_WAIT_S";
const GAVE_UP: &str = r"(?m)^error: \[build-budget\] NOT BUILT: still queued after \d+s, not started";
const EXIT_NOT_RUN: i64 = 64;
const EXIT_QUEUED: i64 = 75;
const EXIT_CANCELLED: i64 = 130;
const LOOK_EVERY: Duration = Duration::from_millis(25);
const TICK_EVERY: Duration = Duration::from_millis(250);
const FOLDER_EVERY: Duration = Duration::from_millis(500);
/// Above what a publish gives the service to follow it.
const FINISH_WITHIN: Duration = Duration::from_secs(240);
/// How long processes told to end are watched before the run goes on to clean up after them.
const GONE_WITHIN: Duration = Duration::from_secs(5);
/// Who asks a run to end that has used its limit up.
const LIMIT: &str = "its time limit";
const MS_PER_SECOND: i64 = 1000;

fn now_ms() -> i64 {
    System::system().now_ms
}

/// Why a run was stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stopped {
    AtLimit,
    By(String),
}

struct Worker<'a> {
    path: &'a str,
    record: Record,
    env: Env,
    shell: String,
    script: String,
    out: File,
    clock: Clock,
    owner: Owner,
    ticked: Instant,
    shown_wait_s: i64,
    child: Option<Child>,
    /// What the command and all it starts are held in.
    tree: Option<StartedTree>,
    stopped: Option<Stopped>,
    /// Until when a command past its limit may go on, being at a step nothing may cut off.
    finishes_by: Option<Instant>,
    live: Option<Live>,
    /// What a stop ended; its build folders stay taken until all of it is gone.
    stopped_tree: Option<StoppedTree>,
}

fn environment(record: &Record, path: &str, kit_root: &str, env: &Env) -> Env {
    let mut env = env.clone();
    if env.get(rebuilt::LOG_ENV).is_none() {
        env.set(rebuilt::LOG_ENV, rebuilt::LOG_VALUE);
    }
    let separator = if cfg!(windows) { ';' } else { ':' };
    let path_list = format!("{}{separator}{}", shim_dir(kit_root), env.get("PATH").unwrap_or(""));
    env.set("PATH", &path_list);
    if !record.text("writer").is_empty() {
        env.set(WRITER_ENV, record.text("writer"));
    }
    env.set(run_end::NOTE_ENV, &run_end::note_path(path));
    env.set(QUEUED_ENV, &format!("{path}.queued"));
    env.set(WAITING_ENV, &waiting_dir(record));
    env.set(MOST_WAIT_ENV, &MOST_QUEUED_S.to_string());
    let window_s = record.whole("windowS");
    if window_s > 0 {
        env.set(WINDOW_END_ENV, &(record.time("startedAt") / MS_PER_SECOND + window_s).to_string());
    }
    env
}

impl Worker<'_> {
    fn text(&self, key: &str) -> &str {
        self.record.text(key)
    }

    fn save(&self) {
        // A record that cannot be written now is written again at its next change.
        let _ = self.record.write(self.path);
    }

    /// Adds a line to the output, which the command writes too.
    fn say(&mut self, text: &str) {
        let _ = self.out.seek(SeekFrom::End(0)).and_then(|_| self.out.write_all(text.as_bytes()));
    }

    /// Looks at the limit, for a cancel note and, while the run waits, whether anybody still wants it, and stops the command
    /// for any of them.
    fn tick(&mut self) {
        if self.stopped.is_some() {
            return;
        }
        self.ticked = Instant::now();
        let is_waiting = waiting_since(&waiting_dir(&self.record)).is_some();
        let is_over = self.clock.tick(now_ms(), is_waiting);
        if let Some(why) = is_waiting.then(|| self.owner.left(now_ms())).flatten() {
            // A note that cannot be written is written at the next look.
            let _ = run_end::ask_to_end(self.path, why);
        }
        self.stopped = run_end::asked_by(self.path).map(Stopped::By).or_else(|| (is_over && self.ends_at_limit()).then_some(Stopped::AtLimit));
        if self.stopped.is_some() {
            self.stop_command();
        } else if self.clock.waited_s() != self.shown_wait_s {
            self.shown_wait_s = self.clock.waited_s();
            self.record.set("waitedS", self.shown_wait_s);
            self.save();
        }
    }

    /// Whether a run that has used its limit up ends now. A command at a step nothing may cut off gets time to finish it.
    fn ends_at_limit(&mut self) -> bool {
        if run_end::ask_to_end(self.path, LIMIT).unwrap_or(true) {
            return true;
        }
        if self.finishes_by.is_none() {
            self.say(&format!("[builds] past its limit, at a step that is not cut off: it has {} s to finish\n", FINISH_WITHIN.as_secs()));
        }
        Instant::now() >= *self.finishes_by.get_or_insert_with(|| Instant::now() + FINISH_WITHIN)
    }

    /// Sleeps `pause`, ticking when it is due; whether the run goes on.
    fn pause(&mut self, pause: Duration) -> bool {
        let until = Instant::now() + pause;
        loop {
            if self.ticked.elapsed() >= TICK_EVERY {
                self.tick();
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.stopped.is_some() {
                return self.stopped.is_none();
            }
            thread::sleep(left.min(TICK_EVERY));
        }
    }

    fn stop_command(&mut self) {
        let (Some(child), Some(tree)) = (&mut self.child, &self.tree) else { return };
        let stopped = StoppedTree::stop(child, tree, self.record.text("cwd"), &self.env);
        self.record.set("stopped", stopped.names().join(", "));
        let told = Instant::now();
        // A git that is still going away reads as one that runs, and its lock would stay.
        while !stopped.is_gone() && told.elapsed() < GONE_WITHIN {
            let _ = child.try_wait();
            thread::sleep(LOOK_EVERY);
        }
        self.stopped_tree = Some(stopped);
        if let Some(lock) = self.release_git_lock() {
            self.say(&format!("[broker] removed {lock}, left by a git the kill ended\n"));
        }
    }

    /// Removes the index lock a git of this run left when it was ended: one written since the run began, while no git runs.
    fn release_git_lock(&self) -> Option<String> {
        let found = exec::git_try(&["rev-parse", "--absolute-git-dir"], self.text("cwd"), &self.env);
        let lock = found.ok.then(|| join(&[found.out.trim(), "index.lock"]))?;
        let written = kit_base::stat_cache::mtime_ms(&fs::metadata(&lock).ok()?);
        let is_git = |name: &str| {
            let name = name.to_lowercase();
            let name = name.strip_suffix(".exe").unwrap_or(&name);
            name == "git" || name.starts_with("git-")
        };
        let rows = process_table::rows()?;
        let is_left = written >= self.record.time("startedAt") as f64 && !rows.is_empty() && !rows.iter().any(|row| is_git(&row.name));
        (is_left && fs::remove_file(&lock).is_ok()).then_some(lock)
    }

    fn start(&mut self) -> bool {
        let Ok((out, errors)) = self.out.try_clone().and_then(|out| Ok((out, self.out.try_clone()?))) else { return false };
        let mut command = hidden(&self.shell);
        command.arg("-c").arg(&self.script).current_dir(self.text("cwd")).env_clear().envs(self.env.iter());
        command.stdin(Stdio::null()).stdout(out).stderr(errors);
        in_own_group(&mut command);
        match command.spawn() {
            Ok(child) => {
                self.tree = Some(StartedTree::closed(&child));
                self.record.set("pid", child.id());
                self.child = Some(child);
                true
            }
            Err(error) => {
                self.say(&format!("[builds] the shell {} did not start: {error}\n", self.shell));
                false
            }
        }
    }

    /// Runs the command to its end and gives its exit.
    fn command_exit(&mut self) -> i64 {
        if !self.start() {
            return EXIT_NOT_RUN;
        }
        loop {
            let ended = self.child.as_mut().map(Child::try_wait);
            match ended {
                Some(Ok(None)) => {}
                Some(Ok(Some(status))) => return status.code().map_or(EXIT_NOT_RUN, i64::from),
                _ => return EXIT_NOT_RUN,
            }
            if self.ticked.elapsed() >= TICK_EVERY {
                self.tick();
            }
            thread::sleep(LOOK_EVERY);
        }
    }

    /// Waits for the build folders the command writes; whether the command may start.
    fn take_folders(&mut self, queue: &mut Option<Queue>) -> bool {
        let Some(queue) = queue else { return true };
        let mut told = String::new();
        loop {
            let blocked = match queue.take() {
                Ok(None) => break,
                Ok(Some(blocked)) => blocked,
                Err(error) => {
                    self.say(&format!("[builds] the queue of the build folders cannot be read, the command starts without it: {error}\n"));
                    break;
                }
            };
            let text = |key: &str, none: &str| blocked.holder.get(key).and_then(|v| v.as_str()).unwrap_or(none).to_string();
            let waits_for = format!("build folder {}, held by run {}: {}", blocked.dir, text("run", "(starting)"), text("command", ""));
            if told != waits_for {
                note_waiting(&waiting_dir(&self.record), std::process::id());
                self.record.set("waitingFor", waits_for.as_str());
                self.say(&format!("[builds] waiting for {waits_for}\n"));
                self.save();
                told = waits_for;
            }
            if !self.pause(FOLDER_EVERY) {
                return false;
            }
        }
        if !told.is_empty() {
            self.tick();
            let _ = fs::remove_file(join(&[&waiting_dir(&self.record), &std::process::id().to_string()]));
            self.record.0.shift_remove("waitingFor");
            self.say(&format!("[builds] build folder free after {} s, starting\n", self.clock.waited_s()));
            self.save();
        }
        self.stopped.is_none()
    }

    /// The command's exit, after one more run when the first failed on a stale link.
    fn settled_exit(&mut self) -> i64 {
        let exit = self.command_exit();
        if exit == 0 || self.stopped.is_some() {
            return exit;
        }
        let log = fs::read(self.text("out")).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let Some(note) = stale_link::retry_note(&log) else { return exit };
        self.say(&format!("\n[broker] {note}\n"));
        self.record.set("recovered", note);
        let exit = self.command_exit();
        self.say(&format!("[broker] retry exit {exit}\n"));
        exit
    }

    /// Whether the run's build gave up waiting for cores, by the file it leaves or, when a pipe hid that, by its last line.
    fn never_started(&self) -> bool {
        let said = || fs::read(self.text("out")).is_ok_and(|bytes| Regex::new(GAVE_UP).is_ok_and(|line| line.is_match(&String::from_utf8_lossy(&bytes))));
        fs::exists(format!("{}.queued", self.path)).unwrap_or(false) || said()
    }

    fn end(mut self, command_exit: i64) {
        // Without a build that waited there is no such folder.
        let _ = remove_folder_beneath(Path::new(&runs_dir(self.text("root"))), Path::new(&waiting_dir(&self.record)));
        let (status, exit) = match &self.stopped {
            Some(Stopped::By(_)) => (CANCELLED, EXIT_CANCELLED),
            Some(Stopped::AtLimit) => (TIMEOUT, command_exit),
            None if self.never_started() => (QUEUED_TIMEOUT, EXIT_QUEUED),
            None => ("ended", command_exit),
        };
        let ended_ms = now_ms();
        self.record.set("status", status);
        self.record.set("exit", exit);
        self.record.set("endedAt", iso_string(ended_ms));
        if let Some(Stopped::By(writer)) = &self.stopped {
            self.record.set("cancelledBy", writer.as_str());
        }
        if shell::applies_pipefail(&self.shell) {
            self.record.set("pipefail", true);
        }
        if self.clock.waited_s() > 0 {
            self.record.set("waitedS", self.clock.waited_s());
        }
        if let Some(reasons) = rebuilt::harvest(self.text("out")) {
            self.record.set("dirty", reasons);
        }
        if let Some(live) = &self.live {
            let line = live.after(&self.env);
            self.say(&line);
        }
        // The note goes last: a command that outlived its stop finds the note or the end of the run, and takes no step more.
        if self.record.write(self.path).is_ok() {
            let _ = fs::remove_file(run_end::note_path(self.path));
        }
        let named = |text: &str| Some(text.to_string()).filter(|text| !text.is_empty());
        let why = named(self.text("why"));
        let finished = Finished {
            ts: iso_string(ended_ms),
            job: self.text("id").to_string(),
            verdict: if status == "ended" { format!("exit{exit}") } else { status.to_string() },
            agent: self.text("writer").split('|').nth(1).and_then(named),
            ticket: None,
            landed: None,
            limit_s: why.is_some().then(|| self.record.whole("limitS") as f64),
            why,
        };
        record_finished(&join(&[self.text("root"), "target", "broker"]), &finished);
    }
}

/// The record at `path`; its writer may still be at it.
fn first_read(path: &str) -> Option<Record> {
    let began = Instant::now();
    loop {
        let read = fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if read.is_some() || began.elapsed().as_secs_f64() * MS_PER_SECOND as f64 > HALF_WRITTEN_MS {
            return read.map(Record);
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Carries out the run whose record lies at `path`; its exit code says whether there was one.
pub fn work(path: &str, kit_root: &str, env: &Env) -> i32 {
    let Some(record) = first_read(path) else { return 1 };
    let opened = OpenOptions::new().write(true).create(true).truncate(true).open(record.text("out"));
    let Ok(out) = opened else { return 1 };
    let env = environment(&record, path, kit_root, env);
    let mut worker = Worker {
        path,
        shell: shell::program(&env).unwrap_or_default(),
        script: shell::script(record.text("command"), kit_root),
        out,
        clock: Clock::new(record.whole("limitS"), now_ms()),
        owner: Owner::new(record.text("writer"), &env),
        ticked: Instant::now(),
        shown_wait_s: 0,
        child: None,
        tree: None,
        stopped: None,
        finishes_by: None,
        live: Live::before(record.text("command"), &env),
        stopped_tree: None,
        env,
        record,
    };
    let folders = built_folders(worker.text("command"), worker.text("cwd"), &worker.env);
    let mut queue = if folders.is_empty() { None } else { Queue::join(folders, worker.text("id"), worker.text("command"), &worker.env).ok() };
    let exit = if worker.take_folders(&mut queue) { worker.settled_exit() } else { EXIT_NOT_RUN };
    let stopped = worker.stopped_tree.take();
    worker.end(exit);
    // The caller has the end by now. The folders go to the next run once nothing of this one writes there.
    while stopped.as_ref().is_some_and(|tree| !tree.is_gone()) {
        thread::sleep(TICK_EVERY);
    }
    drop(queue);
    0
}
