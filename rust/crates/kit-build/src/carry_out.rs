//! A granted build at work: the compile of its round when it leads one, then its own command as written, watched until it
//! ends. Its sources open, and its round goes on, as soon as cargo says it has read them.

use std::cell::RefCell;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Child, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use kit_base::runner::StartedTree;
use kit_base::Env;
use kit_broker::slots::build_width::Width;
use kit_broker::slots::grant_turn::GrantTurn;
use kit_broker::slots::wait_reason::{COMPILING, RUNNING};
use serde_json::json;

use crate::child::{exit_code, is_interrupted, start, Output};
use crate::command::{clamp_jobs, is_quiet};
use crate::copy_runner::with_copy_runner;
use crate::entry::{deeper, EXIT_NOT_STARTED, HELD_ENV};
use crate::error_pipe::Errors;
use crate::job_pool::{JobPool, MAKEFLAGS_ENV};
use crate::{known_break, mark_cleared};
use crate::log::Seen;
use crate::machine::{now_ms, Machine};
use crate::output_watch::{read_line, Said};
use crate::phase::{PhaseWatch, Stretch, POLL_MS};
use crate::priority::{own_number, Level};
use crate::round::{needs_tidying, tidy, Round};
use crate::run::{number_in, Build};
use crate::run_copy::PROGRAM_PRIORITY_ENV;
use crate::slot::Slot;
use crate::stale_link::{heal, Held, SEND_AGAIN};
use crate::storage::Storage;
use crate::waiting::not_built;

const THREAD_ENVS: [&str; 3] = ["CARGO_BUILD_JOBS", "RUST_TEST_THREADS", "NEXTEST_TEST_THREADS"];
/// How often cargo's end is looked for.
const LOOK: Duration = Duration::from_millis(25);

/// The environment of a build: every width cut to the cores held, and the mark that lets nested tools through.
fn held_env(env: &Env, cores: i64) -> Env {
    let mut held = deeper(env);
    held.set(HELD_ENV, &std::process::id().to_string());
    for name in THREAD_ENVS {
        held.set(name, &number_in(env, name).unwrap_or(cores).min(cores).to_string());
    }
    held
}

/// How a watched cargo ended.
enum End {
    Exited(ExitStatus),
    /// The drive was filling up.
    Stopped,
    Lost,
}

/// A build that holds cores.
pub struct Granted<'a> {
    pub build: &'a Build<'a>,
    pub machine: &'a Machine<'a>,
    pub storage: &'a [Storage<'a>],
    pub target_dir: &'a str,
    /// The folder of what is compiled on the way.
    pub objects: &'a str,
    pub level: Level,
    pub slot: Slot,
    pub round: Option<Round>,
    pub seen: Seen,
    /// The folders the call compiles.
    pub scope: &'a [String],
    pub writer: &'a str,
    /// The job tokens of a build that may grow past its grant.
    pub pool: Option<JobPool>,
}

impl Granted<'_> {
    /// The folder this build holds, as the clearing of a failed link needs it.
    fn held<'s>(&'s self, scope: &'s [String]) -> Held<'s> {
        Held { objects: self.objects, scope, began_ms: self.seen.compile_start.unwrap_or_else(now_ms), at: self.machine.place() }
    }

    /// `env` with the pool named, so cargo takes its width from it.
    fn pooled(&self, mut env: Env) -> Env {
        if let Some(pool) = &self.pool {
            env.set(MAKEFLAGS_ENV, &pool.makeflags());
        }
        env
    }

    /// This build's cargo has read the sources: its round goes on, and without one its sources are open.
    fn pass(&mut self) {
        if self.seen.passed.is_some() {
            return;
        }
        let now = now_ms();
        self.seen.passed = Some(now);
        let closed = match self.round.as_mut() {
            Some(round) => {
                round.pass();
                round.closed_for(now)
            }
            None => Some(now - self.slot.taken_ms),
        };
        self.seen.opened = closed.map(|ms| (now, ms));
        let Build { args, judged, env, .. } = *self.build;
        if judged.speaks_for_others() {
            let began = self.seen.compile_start.unwrap_or(now);
            mark_cleared::record(self.scope, self.writer, began, self.machine.place());
            mark_cleared::clear(args, judged, self.scope, began, now, env);
        }
    }

    /// Lets the build go once its sources are read, as cargo's own output says. The round goes on first: its record keeps the
    /// sources closed when this build's hold no longer does.
    fn on_said(&mut self, said: Said) {
        let runs = self.build.judged.runs;
        self.seen.note(&said);
        if said == Said::Started {
            self.pass();
        }
        match said {
            Said::Started if runs => self.slot.release(),
            Said::Started => self.slot.update(json!({ "phase": RUNNING, "rustc": 0 })),
            Said::DocTests if !runs => self.slot.update(json!({ "phase": COMPILING })),
            _ => {}
        }
    }

    /// Waits for `child`, keeping the hold's charge, the drive and the round in view. `errors` is its error stream where that
    /// is read, and all of it has been passed on when this returns.
    fn wait_for(&mut self, child: &mut Child, tests: bool, mut errors: Option<Errors>) -> End {
        let tree = StartedTree::of(child);
        // This process may be killed alone. Its hold is over then, so its compile ends with it; tests that run do not.
        // A quiet cargo does not say when they start.
        tree.ends_with_this_process(!self.seen.blind);
        let stretch = self.pool.as_ref().map(|pool| Stretch { ceiling: pool.ceiling() });
        let width = self.pool.as_ref().map_or(self.slot.granted, JobPool::cores);
        let mut phase = PhaseWatch::new(child.id(), tests, self.machine.width() == Width::Scope, width).stretching(stretch);
        let mut polled = Instant::now();
        let mut stopped = false;
        let status = loop {
            let said = match errors.as_mut() {
                Some(errors) => errors.next(LOOK),
                None => {
                    thread::sleep(LOOK);
                    None
                }
            };
            if let Some(line) = said {
                match line {
                    Said::Started => tree.ends_with_this_process(false),
                    Said::DocTests => tree.ends_with_this_process(true),
                    _ => {}
                }
                self.on_said(line);
                continue;
            }
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            if polled.elapsed().as_millis() < POLL_MS as u128 {
                continue;
            }
            polled = Instant::now();
            let machine = self.machine;
            // A hold grows in the turn to take cores, which lasts until its record says so.
            let take_turn = || GrantTurn::take(&machine.dir, Duration::ZERO).ok().flatten();
            let turn = RefCell::new(None);
            let free = || {
                if turn.borrow().is_none() {
                    *turn.borrow_mut() = take_turn();
                }
                if turn.borrow().is_some() { machine.free_cores() } else { 0 }
            };
            let waiting = || machine.look().is_ok_and(|seen| seen.tickets.iter().any(|ticket| !seen.is_idle(ticket, "")));
            phase.poll(&mut self.slot, now_ms(), free, waiting);
            drop(turn);
            if let Some(pool) = self.pool.as_mut().filter(|pool| pool.cores() != phase.granted()) {
                eprintln!("[build-budget] now running on {} cores", phase.granted());
                pool.grow(phase.granted());
            }
            if self.round.is_some() && machine.holds().is_ok_and(|holds| needs_tidying(&holds, now_ms())) {
                let turn = take_turn();
                if let Some(seen) = turn.as_ref().and_then(|_| machine.look().ok()) {
                    tidy(&machine.dir, &seen.holds, &seen.tickets, seen.now_ms);
                }
            }
            if let Some(why) = self.storage.iter().find_map(|storage| storage.poll(now_ms())).filter(|_| !stopped && !self.slot.is_released()) {
                eprintln!("{}", not_built(&why));
                stopped = true;
                self.seen.drive_full = true;
                tree.end(child);
            }
        };
        // What cargo left running, such as a compiler's helper that other builds use too, goes on.
        tree.ends_with_this_process(false);
        errors.map_or_else(Vec::new, Errors::rest).into_iter().for_each(|line| self.on_said(line));
        match status {
            _ if stopped => End::Stopped,
            Some(status) => End::Exited(status),
            None => End::Lost,
        }
    }

    /// Compiles the targets of the whole round, its output in a file beside the target folder's other records. A fault ends
    /// the round; then every build, this one too, compiles alone and reports its own. False when this one stops here, the drive
    /// full or the command interrupted.
    pub fn compile_round(&mut self, call: &[String]) -> bool {
        let log = Path::new(self.target_dir).join("broker").join("merged-build.log");
        let file = std::fs::create_dir_all(log.parent().unwrap_or(Path::new("."))).and_then(|()| std::fs::File::create(&log));
        let mut env = self.pooled(held_env(self.build.env, self.slot.granted));
        env.set("CARGO_TARGET_DIR", self.target_dir);
        self.seen.compile_start = Some(now_ms());
        let others = self.round.as_ref().map_or(0, |round| round.size - 1);
        eprintln!("[build-round] this build first compiles for {others} queued build(s) too, its output in {}; then it runs as written", log.display());
        // A file that could not be made anew may hold the output of an earlier compile.
        let is_new = file.is_ok();
        let child = file.ok().and_then(|file| start(self.build.real, call, &env, Some(self.level), Output::File(file)));
        let end = child.map_or(End::Lost, |mut child| self.wait_for(&mut child, false, None));
        let printed = is_new.then(|| std::fs::read(&log).ok()).flatten().map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        for said in printed.lines().filter_map(read_line) {
            // Another member's error is not this build's.
            if matches!(said, Said::Crate(_)) {
                self.seen.note(&said);
            }
        }
        if is_interrupted() {
            self.round = None;
            eprintln!("{}", not_built("it was interrupted"));
            return false;
        }
        if matches!(&end, End::Exited(status) if status.success()) {
            return true;
        }
        let scope = self.round.as_ref().map_or_else(Vec::new, |round| round.scope.clone());
        heal(&printed, &self.held(&scope), "The builds that wait for this compile now compile it anew.");
        self.round = None;
        if matches!(end, End::Stopped) {
            return false;
        }
        eprintln!("[build-round] the compile shared with the queued builds failed, so each compiles alone ({})", log.display());
        true
    }

    /// Runs the command as written and answers with its exit code.
    pub fn run_own(&mut self) -> i32 {
        let Build { args, cwd, env, judged, real, .. } = *self.build;
        let mut env = self.pooled(held_env(env, self.slot.granted));
        let mut clamped = clamp_jobs(args, self.slot.granted);
        crate::harness::limit(self.build, &mut clamped, self.slot.granted);
        let copied = with_copy_runner(&clamped, &judged.sub, cwd, &env);
        if judged.runs && copied.is_some() {
            env.set(PROGRAM_PRIORITY_ENV, &own_number().to_string());
        }
        // A program that no copier starts could not be put back at its own priority, so that call is not lowered.
        let level = (!judged.runs || copied.is_some()).then_some(self.level);
        let is_read = judged.runs || judged.tests;
        self.seen.compile_start.get_or_insert(now_ms());
        self.seen.blind = is_read && is_quiet(args, cwd, &env);
        if is_read && !self.seen.blind {
            self.seen.crates.get_or_insert_default();
        }
        // A terminal keeps cargo's own stream; anything else is read for the errors of a failed compile.
        let (output, errors) = if is_read || !std::io::stderr().is_terminal() {
            match Errors::open(std::io::stderr()) {
                Ok((stream, errors)) => (Output::Errors(stream), Some(errors)),
                Err(why) => {
                    eprintln!("{}", not_built(&format!("its error stream could not be opened: {why}")));
                    return EXIT_NOT_STARTED;
                }
            }
        } else {
            (Output::Inherit, None)
        };
        let Some(mut child) = start(real, &copied.unwrap_or(clamped), &env, level, output) else {
            return EXIT_NOT_STARTED;
        };
        let end = self.wait_for(&mut child, judged.tests, errors);
        if matches!(&end, End::Exited(status) if status.success()) {
            self.pass();
        }
        // Noted while the sources are still closed, so the files marked are those that failed.
        if judged.speaks_for_others() && self.seen.passed.is_none() && matches!(&end, End::Exited(status) if !status.success()) {
            let at = self.machine.place();
            let (flags, now) = (known_break::flags_of(args, at), now_ms());
            known_break::note(self.scope, &flags, self.writer, &self.seen.errors, self.seen.compile_start.unwrap_or(now), now, at);
        }
        // While the folder is still this build's alone.
        if matches!(&end, End::Exited(status) if !status.success()) {
            heal(&self.seen.linker, &self.held(self.scope), SEND_AGAIN);
        }
        if let Some(round) = &mut self.round {
            round.end();
        }
        self.slot.release();
        self.storage.iter().for_each(Storage::after_build);
        match end {
            End::Exited(status) => exit_code(status),
            End::Stopped => child.wait().map_or(EXIT_NOT_STARTED, exit_code),
            End::Lost => EXIT_NOT_STARTED,
        }
    }
}
