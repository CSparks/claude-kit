//! One compiling cargo call from its wait to its exit code (scripts/broker/build-run.mjs).

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::runner::StartedTree;
use kit_base::Env;
use kit_broker::slots::build_width::{target_dir_of, target_is_cold, width_for, Width};
use kit_broker::slots::cargo_scope_dirs::compiled_scope;
use kit_broker::slots::cargo_targets::Targets;
use kit_broker::slots::queue_order::{text, CHECK, TEST};
use kit_broker::slots::wait_reason::{COMPILING, RUNNING};
use kit_broker::slots::write_window::START_WAIT_S;
use serde_json::{json, Map, Value};

use crate::align::align_sources;
use crate::child::{exit_code, start, Output};
use crate::command::{clamp_jobs, config_jobs, requested_jobs, Judged};
use crate::copy_runner::with_copy_runner;
use crate::entry::{deeper, hand_over, Kit, EXIT_NOT_STARTED, EXIT_QUEUED, EXIT_REFUSED, HELD_ENV};
use crate::machine::{now_ms, Machine, Seen};
use crate::output_watch::{watch, Said};
use crate::phase::{PhaseWatch, POLL_MS};
use crate::log::command_text;
use crate::priority::{own_number, Level};
use crate::queue::{acquire, Request, Waiting};
use crate::refusals::{foreign_target, unloaded_config_warnings};
use crate::slot::Slot;
use crate::storage::Storage;
use crate::waiting::{clear_waiting, gave_up, mark_waiting, not_built, note_give_up};
use crate::window_gate::START_WAIT_MS;

const DEFAULT_MAX_WAIT_S: i64 = 280;
const WRITER_ENV: &str = "CLAUDE_KIT_BUILD_WRITER";
const PROGRAM_PRIORITY_ENV: &str = "CLAUDE_KIT_RUN_PRIORITY";
const THREAD_ENVS: [&str; 3] = ["CARGO_BUILD_JOBS", "RUST_TEST_THREADS", "NEXTEST_TEST_THREADS"];
/// How often cargo's end is looked for.
const LOOK: Duration = Duration::from_millis(25);
/// How long the last lines of an ended cargo are waited for: something it started may hold its error stream open.
const LAST_LINES: Duration = Duration::from_secs(1);

pub struct Build<'a> {
    pub kit: &'a Kit,
    /// The real cargo.
    pub real: &'a str,
    pub args: &'a [String],
    pub judged: &'a Judged,
    pub cwd: &'a str,
    pub env: &'a Env,
}

fn number_in(env: &Env, name: &str) -> Option<i64> {
    env.get(name).and_then(|value| value.trim().parse().ok()).filter(|count| *count > 0)
}

/// Says what the build waits for, and gives up after its limit. Time spent on another writer's edit does not count.
struct Told<'a> {
    env: &'a Env,
    wanted: i64,
    max_wait_s: i64,
    since_ms: i64,
    told: bool,
}

impl Waiting for Told<'_> {
    fn gives_up(&mut self, seen: &Seen, parked_ms: i64) -> bool {
        if !self.told {
            self.told = true;
            mark_waiting(self.env);
            let budget = seen.limits.budget;
            eprintln!(
                "[build-budget] queued for {} cores (budget {budget}); waits up to {} s for them, then exits not started\n{}{}",
                self.wanted.min(budget),
                self.max_wait_s,
                seen.holder_line(),
                seen.readout()
            );
        }
        now_ms() - parked_ms > self.since_ms + self.max_wait_s * 1000
    }

    fn parked(&mut self, window: &Value) {
        let writer = Some(text(window, "writer")).filter(|writer| !writer.is_empty()).unwrap_or("another writer");
        eprintln!(
            "[build-budget] holding the start up to {START_WAIT_S}s: {writer} has an edit to {} under way, to land first (one begun from now on does not hold this build); the queue goes on without this build meanwhile",
            text(window, "file")
        );
    }
}

/// The environment of the build: every width cut to the cores held, and the mark that lets nested tools through.
fn held_env(env: &Env, cores: i64) -> Env {
    let mut held = deeper(env);
    held.set(HELD_ENV, &std::process::id().to_string());
    for name in THREAD_ENVS {
        held.set(name, &number_in(env, name).unwrap_or(cores).min(cores).to_string());
    }
    held
}

/// Lets the build go once its sources are read, as its own output says.
fn on_said(said: Said, runs: bool, slot: &mut Slot) {
    match said {
        Said::TestStarted if !runs => slot.update(json!({ "phase": RUNNING, "rustc": 0 })),
        Said::DocTests if !runs => slot.update(json!({ "phase": COMPILING })),
        Said::ProgramStarted if runs => slot.release(),
        _ => {}
    }
}

fn next_said(said: &mut Option<Receiver<Said>>, wait: Duration) -> Option<Said> {
    match said.as_ref().map(|said| said.recv_timeout(wait)) {
        Some(Ok(line)) => Some(line),
        Some(Err(RecvTimeoutError::Timeout)) => None,
        Some(Err(RecvTimeoutError::Disconnected)) => {
            *said = None;
            None
        }
        None => {
            thread::sleep(wait);
            None
        }
    }
}

impl Build<'_> {
    /// The command as it is run on `cores` cores, and whether its programs are started as copies.
    fn own_call(&self, cores: i64, env: &Env) -> (Vec<String>, bool) {
        let clamped = clamp_jobs(self.args, cores);
        match with_copy_runner(&clamped, &self.judged.sub, self.cwd, env, self.kit) {
            Some(copied) => (copied, true),
            None => (clamped, false),
        }
    }

    /// Runs the command as written and answers with its exit code.
    fn run_own(&self, slot: &mut Slot, machine: &Machine, storage: &Storage, level: Level) -> i32 {
        let mut env = held_env(self.env, slot.granted);
        let (args, copied) = self.own_call(slot.granted, &env);
        let (runs, tests) = (self.judged.runs, self.judged.tests);
        if runs && copied {
            env.set(PROGRAM_PRIORITY_ENV, &own_number().to_string());
        }
        // A program that no copier starts could not be put back at its own priority, so that call is not lowered.
        let level = (!runs || copied).then_some(level);
        let output = if runs || tests { Output::ReadErrors } else { Output::Inherit };
        let Some(mut child) = start(self.real, &args, &env, level, output) else {
            slot.release();
            return EXIT_NOT_STARTED;
        };
        let tree = StartedTree::of(&child);
        let mut said = child.stderr.take().map(|errors| watch(errors, std::io::stderr()));
        let mut phase = PhaseWatch::new(child.id(), tests, machine.width() == Width::Scope, slot.granted);
        let mut polled = Instant::now();
        let mut stopped = false;
        let status = loop {
            if let Some(line) = next_said(&mut said, LOOK) {
                on_said(line, runs, slot);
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
            phase.poll(slot, now_ms(), || machine.free_cores());
            if let Some(why) = storage.poll(now_ms()).filter(|_| !stopped && !slot.is_released()) {
                eprintln!("{}", not_built(&why));
                stopped = true;
                tree.end(&mut child);
            }
        };
        let end = Instant::now() + LAST_LINES;
        while said.is_some() && Instant::now() < end {
            next_said(&mut said, LOOK);
        }
        slot.release();
        storage.after_build();
        status.map_or(EXIT_NOT_STARTED, exit_code)
    }
}

/// Waits for cores and runs the command under them.
pub fn run_gated(build: &Build) -> i32 {
    let Build { args, cwd, env, judged, .. } = *build;
    if let Some(refused) = foreign_target(&target_dir_of(args, env, "", cwd), args, cwd) {
        eprintln!("{refused}\n{}", not_built("the target folder was refused (above)"));
        return EXIT_REFUSED;
    }
    let asked = requested_jobs(args)
        .or_else(|| number_in(env, "CARGO_BUILD_JOBS"))
        .or_else(|| config_jobs(cwd))
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |count| count.get() as i64));
    let scope = compiled_scope(args, cwd, build.real, env);
    let target_dir = target_dir_of(args, env, &scope.target_dir, cwd);
    let storage = Storage::new(args, &target_dir, cwd, env, build.kit);
    if storage.is_short() {
        return hand_over(build.kit, args, cwd, env, "the drive is under its floor and old output has to be cleared first");
    }
    for warning in unloaded_config_warnings(args, cwd, env) {
        eprintln!("{warning}");
    }
    let machine = match Machine::new(env, cwd) {
        Ok(machine) => machine,
        Err(error) => return hand_over(build.kit, args, cwd, env, &format!("the slot folder cannot be used: {error}")),
    };
    let wanted = if requested_jobs(args).is_some() { asked } else { width_for(asked, scope.crates, target_is_cold(&target_dir), machine.width()) };
    if wanted < asked {
        eprintln!("[build-budget] cargo asked for {asked} cores; sized to {wanted} for {} crates in a warm target folder", scope.crates);
    }
    let mut meta = Map::new();
    meta.insert("scope".into(), json!(scope.scope));
    meta.insert("scopeVia".into(), Value::Object(scope.via.clone()));
    meta.insert("scopeReason".into(), scope.reason.clone().into());
    meta.insert("writer".into(), env.get(WRITER_ENV).unwrap_or("").into());
    meta.insert("targetDir".into(), target_dir.clone().into());
    meta.insert("crates".into(), scope.crates.into());
    if let Some(kind) = if judged.sub == CHECK { Some(CHECK) } else { judged.tests.then_some(TEST) } {
        meta.insert("kind".into(), kind.into());
    }
    if let Some(targets) = Targets::selected_by(args) {
        meta.insert("targets".into(), targets.to_value());
    }
    let label = command_text(args);
    let max_wait_s = number_in(env, "CLAUDE_KIT_BUILD_MAX_WAIT_S").unwrap_or(DEFAULT_MAX_WAIT_S);
    let mut told = Told { env, wanted, max_wait_s, since_ms: now_ms(), told: false };
    let outcome = match acquire(&machine, Request { label: &label, jobs: wanted, meta, park_cap_ms: START_WAIT_MS }, &mut told) {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("{}", not_built(&format!("the build queue cannot be read or written: {error}")));
            return EXIT_NOT_STARTED;
        }
    };
    clear_waiting(env);
    let Some(mut slot) = outcome.slot else {
        if let Ok(seen) = machine.look() {
            eprintln!("{}{}", seen.holder_line(), seen.readout());
        }
        eprintln!("{}", gave_up(max_wait_s));
        note_give_up(env);
        return EXIT_QUEUED;
    };
    let folder = if target_dir.is_empty() { jspath::join(Style::native(), &[cwd, "target"]) } else { target_dir.clone() };
    // A tree that cannot be aligned builds as cargo sees it.
    let _ = align_sources(cwd, &folder, env);
    if wanted > slot.granted {
        eprintln!("[build-budget] cargo asked for {wanted} cores, running on {}", slot.granted);
    }
    let level = if machine.limits().game { Level::Lowest } else { Level::BelowNormal };
    build.run_own(&mut slot, &machine, &storage, level)
}
