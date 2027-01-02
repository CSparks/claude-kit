//! One compiling cargo call from its wait to its exit code (scripts/broker/build-run.mjs).

use std::thread;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::build_budget::{project_switch, read_budget_config};
use kit_broker::slots::build_width::{target_dir_of, target_is_cold, width_for, Width};
use kit_broker::slots::cargo_scope_dirs::{compiled_scope, Scope};
use kit_broker::slots::cargo_targets::Targets;
use kit_broker::slots::command_text::tool_text;
use kit_broker::slots::queue_order::{text, CHECK, TEST};
use kit_broker::slots::slot_write::ticket_name;
use kit_broker::slots::to_compile::missing_dependencies;
use kit_broker::slots::write_window::START_WAIT_S;
use serde_json::{json, Map, Value};

use crate::{edits_first, known_break, log, machine};
use crate::align::align_sources;
use crate::carry_out::Granted;
use crate::command::{config_jobs, is_quiet, requested_jobs, without_jobs, Judged, CARGO};
use crate::entry::{Kit,EXIT_NOT_STARTED, EXIT_QUEUED, EXIT_REFUSED};
use crate::job_pool::{JobPool, MAKEFLAGS_ENV};
use crate::log::BuildLog;
use crate::machine::{now_ms, Machine};
use crate::priority::Level;
use crate::queue::{acquire, Request, Waiting};
use crate::refusals::{foreign_target, unloaded_config_warnings};
use crate::replaced;
use crate::round::Round;
use crate::share::Share;
use crate::storage::Storage;
use crate::waiting::{clear_waiting, gave_up, mark_waiting, not_built, note_give_up};
use crate::window_gate::{await_edits, edits_on_their_way, wait_for_admitted, MOST_ON_MARKS_MS, QUIET_MS, START_WAIT_MS};

const DEFAULT_MAX_WAIT_S: i64 = 280;
/// The most a build waits for another writer to mend a broken source, however long it may queue for cores.
const MOST_ON_BROKEN_S: i64 = 1200;
const CARGO_FAILED: i32 = 101;
pub const WRITER_ENV: &str = "CLAUDE_KIT_BUILD_WRITER";
/// `off` lets every build compile alone, as in the Node runner.
const MERGE_ENV: &str = "CLAUDE_KIT_BUILD_MERGE";

#[derive(Clone, Copy)]
pub struct Build<'a> {
    pub kit: &'a Kit,
    /// The name of the tool called, cargo or one that starts it.
    pub tool: &'a str,
    /// The real tool.
    pub real: &'a str,
    /// The real cargo, asked about the workspace.
    pub cargo: &'a str,
    pub args: &'a [String],
    pub judged: &'a Judged,
    pub cwd: &'a str,
    pub env: &'a Env,
}

pub fn number_in(env: &Env, name: &str) -> Option<i64> {
    env.get(name).and_then(|value| value.trim().parse().ok()).filter(|count| *count > 0)
}

/// Says what the build waits for, and gives up after its limit. Time spent on another writer's edit does not count.
struct Told<'a> {
    env: &'a Env,
    wanted: i64,
    max_wait_s: i64,
    since_ms: i64,
    told: bool,
    /// How long edits let through may still hold the build, over all its turns in the queue.
    marks_left_ms: i64,
}

impl Told<'_> {
    /// Takes time that went to edits out of the limit.
    fn credit(&mut self, on_edits_ms: i64) {
        self.since_ms += on_edits_ms;
    }

    fn is_over(&self, now_ms: i64, parked_ms: i64) -> bool {
        now_ms - parked_ms > self.since_ms + self.max_wait_s * 1000
    }
}

impl Waiting for Told<'_> {
    fn gives_up(&mut self, seen: &machine::Seen, parked_ms: i64) -> bool {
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
        self.is_over(now_ms(), parked_ms)
    }

    fn marks_left_ms(&self) -> i64 {
        self.marks_left_ms
    }

    fn parked(&mut self, window: &Value) {
        if let Some(error) = window.get("broken").and_then(Value::as_str) {
            eprintln!("[build-budget] holding the start: the crate does not compile ({error}); it starts once an edit lands in the crate, or in 90 s at most");
            return;
        }
        let writer = Some(text(window, "writer")).filter(|writer| !writer.is_empty()).unwrap_or("another writer");
        eprintln!(
            "[build-budget] holding the start up to {START_WAIT_S}s: {writer} has an edit to {} under way, to land first (one begun from now on does not hold this build); the queue goes on without this build meanwhile",
            text(window, "file")
        );
    }
}

/// Whether builds of this project share their compiles: `"round"` in the budget file, on unless it says off, and the
/// switches of the Node runner's merged compile.
fn shares(env: &Env, machine: &Machine) -> bool {
    let file = machine.config_file();
    let is_off = |value: Option<&str>| value.is_some_and(|value| value.eq_ignore_ascii_case("off"));
    let merges = match env.get(MERGE_ENV) {
        Some(set) if !set.is_empty() => !is_off(Some(set)),
        _ => read_budget_config(&file).merge,
    };
    merges && !is_off(project_switch(&file, "round", machine.cwd).as_deref()) && machine.width() != Width::Full
}

/// The quiet time of this project's builds: `"quiet"` in the budget file, on unless it says off.
fn quiet_ms(machine: &Machine) -> i64 {
    let off = project_switch(&machine.config_file(), "quiet", machine.cwd).is_some_and(|value| value.eq_ignore_ascii_case("off"));
    if off { 0 } else { QUIET_MS }
}

fn separate(build: &str, target: &str) -> bool {
    let key = |path: &str| crate::refusals::comparable(&jspath::normalize(Style::native(), path));
    !build.is_empty() && key(build) != key(target)
}

/// What the build's ticket and its hold say of it.
fn meta_of(build: &Build, scope: &Scope, target_dir: &str) -> Map<String, Value> {
    let mut meta = Map::new();
    meta.insert("scope".into(), json!(scope.scope));
    meta.insert("scopeVia".into(), Value::Object(scope.via.clone()));
    meta.insert("scopeReason".into(), scope.reason.clone().into());
    meta.insert("writer".into(), build.env.get(WRITER_ENV).unwrap_or("").into());
    meta.insert("targetDir".into(), target_dir.into());
    if separate(&scope.build_dir, target_dir) {
        meta.insert("buildDir".into(), scope.build_dir.clone().into());
    }
    meta.insert("crates".into(), scope.crates.into());
    if let Some(kind) = if build.judged.sub == CHECK { Some(CHECK) } else { build.judged.tests.then_some(TEST) } {
        meta.insert("kind".into(), kind.into());
    }
    if let Some(targets) = Targets::selected_by(build.args) {
        meta.insert("targets".into(), targets.to_value());
    }
    let asks_no_run = build.args.iter().take_while(|arg| *arg != "--").any(|arg| arg == "--no-run");
    if !build.judged.runs && (!build.judged.tests || asks_no_run) {
        meta.insert(replaced::COMPILE_ONLY.into(), true.into());
    }
    meta
}

fn note_round(line: &mut Value, round: Option<&Round>) {
    if let Some(round) = round {
        line["round"] = json!({ "id": round.id, "members": round.size, "leads": round.leads });
    }
}

/// An explicit --config can be an inline assignment or a file relative to Cargo's cwd.
fn overrides(args: &[String], cwd: &str, key: &str) -> bool {
    kit_broker::slots::cargo_metadata_read::configs(args).into_iter().any(|value| {
        let has_key = |table: toml::Table| table.get("build").is_some_and(|build| build.get(key).is_some());
        if let Ok(table) = value.parse::<toml::Table>() {
            return has_key(table);
        }
        let file = jspath::resolve(Style::native(), cwd, &[value]);
        kit_base::local_files::read_text(&file).ok().and_then(|s| s.parse().ok()).is_some_and(has_key)
    })
}

/// Waits for cores and runs the command under them.
pub fn run_gated(build: &Build) -> i32 {
    let Build { args, cwd, env, judged, .. } = *build;
    let scope = compiled_scope(args, cwd, build.cargo, env);
    let target_dir = target_dir_of(args, env, &scope.target_dir, cwd);
    let split = separate(&scope.build_dir, &target_dir);
    let outputs = std::iter::once(target_dir.as_str()).chain(split.then_some(scope.build_dir.as_str()));
    let known = !scope.target_dir.is_empty();
    let private = kit_broker::slots::cargo_metadata_read::private_target(args, env, known) || (known && overrides(args, cwd, "target-dir"));
    let explicit_build = known && (env.non_empty("CARGO_BUILD_BUILD_DIR").is_some() || overrides(args, cwd, "build-dir"));
    // A member's leftover lockfile cannot redefine Cargo's workspace.
    let (source_args, root) = if scope.workspace_root.is_empty() { (args, cwd) } else { (&[][..], scope.workspace_root.as_str()) };
    for (index, dir) in outputs.clone().enumerate() {
        if let Some(refused) = foreign_target(dir, source_args, root) {
            if !((index == 0 && private) || ((index == 1 || !split) && explicit_build)) {
                eprintln!("{}", refused.replacen("refused:", "warning: inherited output:", 1));
                continue;
            }
            eprintln!("{refused}\n{}", not_built("the target folder was refused (above)"));
            return EXIT_REFUSED;
        }
    }
    // Others queue for the workspace's own target folder, so no `-j` keeps a build narrow there.
    let wider = without_jobs(args);
    let build = if wider != args && !private {
        eprintln!("[build-budget] -j set aside: other builds queue for this target folder, so this one takes the free cores; a --target-dir of its own keeps -j");
        &Build { args: &wider, ..*build }
    } else {
        build
    };
    let args = build.args;
    let asked = requested_jobs(args)
        .or_else(|| number_in(env, "CARGO_BUILD_JOBS"))
        .or_else(|| config_jobs(cwd))
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |count| count.get() as i64));
    for warning in unloaded_config_warnings(args, cwd, env) {
        eprintln!("{warning}");
    }
    let machine = match Machine::new(env, cwd) {
        Ok(machine) => machine,
        Err(error) => {
            eprintln!("{}", not_built(&format!("the folder of the build budget cannot be used: {error}")));
            return EXIT_NOT_STARTED;
        }
    };
    let storage: Vec<_> = outputs.map(|dir| Storage::new(args, dir, cwd, env, build.kit)).collect();
    if let Some(no_room) = storage.iter().find_map(Storage::make_room) {
        eprintln!("{}", not_built(&no_room));
        return EXIT_REFUSED;
    }
    // What has to be compiled: the local crates and the dependencies with nothing built yet. Unread metadata stays 0.
    let objects = if split { &scope.build_dir } else { &target_dir };
    let to_compile = if scope.crates == 0 { 0 } else { scope.crates + missing_dependencies(args, &judged.sub, objects, cwd, build.cargo, env) };
    let wanted = if requested_jobs(args).is_some() { asked } else { width_for(asked, to_compile, target_is_cold(objects), machine.width()) };
    if wanted < asked {
        eprintln!("[build-budget] cargo asked for {asked} cores; sized to {wanted} for {to_compile} crates in a warm target folder");
    }
    let mut meta = meta_of(build, &scope, &target_dir);
    // A quiet cargo does not say when it has read the sources.
    let share = Share::of(args, &judged.sub, cwd, &target_dir, env).filter(|_| !split && shares(env, &machine) && !is_quiet(args, cwd, env));
    if let Some(share) = &share {
        share.mark(&mut meta);
    }
    let label = tool_text(build.tool, args, &judged.named);
    let max_wait_s = number_in(env, "CLAUDE_KIT_BUILD_MAX_WAIT_S").unwrap_or(DEFAULT_MAX_WAIT_S);
    let ticket = ticket_name(now_ms());
    let log = BuildLog::begin(build, &ticket, &meta, share.as_ref());
    let starts = env.starts();
    let mut told = Told { env, wanted, max_wait_s, since_ms: now_ms(), told: false, marks_left_ms: MOST_ON_MARKS_MS };
    let writer = meta.get("writer").and_then(Value::as_str).unwrap_or("").to_string();
    let flags = known_break::flags_of(args, machine.place());
    let mut on_broken_ms = 0;
    let mut on_edits_ms = 0;
    let (mut outcome, slot, waiting_starts) = loop {
        let request = Request { ticket: ticket.clone(), label: &label, jobs: wanted, meta: meta.clone(), park_cap_ms: START_WAIT_MS, quiet_ms: quiet_ms(&machine) };
        let mut outcome = match acquire(&machine, request, &mut told) {
            Ok(outcome) => outcome,
            Err(error) => {
                eprintln!("{}", not_built(&format!("the build queue cannot be read or written: {error}")));
                clear_waiting(env);
                log.lost_its_queue(EXIT_NOT_STARTED);
                return EXIT_NOT_STARTED;
            }
        };
        clear_waiting(env);
        told.credit(outcome.waited.edit);
        told.marks_left_ms = (told.marks_left_ms - outcome.on_marks_ms).max(0);
        let waiting_starts = env.starts() - starts;
        let Some(mut slot) = outcome.slot.take() else {
            if let Ok(seen) = machine.look() {
                eprintln!("{}{}", seen.holder_line(), seen.readout());
            }
            eprintln!("{}", gave_up(max_wait_s));
            note_give_up(env);
            log.gave_up(&outcome, waiting_starts, EXIT_QUEUED);
            return EXIT_QUEUED;
        };
        // A round's member compiled with it; any other may only be able to repeat a failure.
        let known = (outcome.round.is_none() && judged.speaks_for_others()).then(|| known_break::standing(&scope.scope, &flags, &writer, now_ms(), machine.place())).flatten();
        let Some(known) = known else {
            if outcome.round.is_some() || !edits_on_their_way(&scope.scope, machine.place()) {
                break (outcome, slot, waiting_starts);
            }
            if told.marks_left_ms == 0 {
                eprintln!("[build-budget] starting although edits of one message are still landing: it has waited for them as long as a build may, so it may compile half of that change");
                break (outcome, slot, waiting_starts);
            }
            // A build holding its cores would hold the message's next edit, and each would wait for the other.
            slot.release();
            eprintln!("[build-budget] edits to its sources are landing: it gives its cores back and asks again once they are in");
            let waited = await_edits(&scope.scope, machine.place(), &mut told.marks_left_ms);
            told.credit(waited);
            on_edits_ms += waited;
            continue;
        };
        let mut more = BuildLog::of_grant(&outcome, waiting_starts, slot.granted, slot.taken_ms);
        slot.release();
        if !known.own {
            eprintln!("{}\n[build-budget] another writer's source: this build waits for it to be written, holding no cores", known.said);
            let began = now_ms();
            let until_ms = (told.since_ms + max_wait_s * 1000).min(began + MOST_ON_BROKEN_S * 1000);
            let written = known_break::await_write(&scope.scope, &flags, &writer, until_ms, machine.place());
            on_broken_ms += now_ms() - began;
            if written {
                continue;
            }
        }
        eprintln!("{}", known.said);
        more["known_break"] = true.into();
        more["waited_on_broken_ms"] = on_broken_ms.into();
        log.end(more, &log::Seen::default(), CARGO_FAILED);
        return CARGO_FAILED;
    };
    outcome.waited.admitted += on_edits_ms;
    if wanted > slot.granted {
        eprintln!("[build-budget] cargo asked for {wanted} cores, running on {}", slot.granted);
    }
    let level = if machine.limits().game { Level::Lowest } else { Level::BelowNormal };
    let (cores, closed_ms) = (slot.granted, slot.taken_ms);
    let round = outcome.round.take();
    // A build may grow up to what it asked for; an explicit width, a run and a jobserver of the caller's stay as they are.
    let grows = build.tool == CARGO && requested_jobs(args).is_none() && !judged.runs && env.get(MAKEFLAGS_ENV).is_none() && machine.width() == Width::Scope;
    let pool = grows.then(|| JobPool::new(cores, asked.min(machine.limits().budget))).flatten();
    let mut granted = Granted { build, machine: &machine, storage: &storage, target_dir: &target_dir, objects, level, slot, round, seen: log::Seen::default(), scope: &scope.scope, writer: &writer, pool };
    let mut goes_on = true;
    let mut more;
    if granted.round.is_none() {
        // A round that cannot be written leaves each build to compile alone.
        let ticket = outcome.ticket.clone();
        let share = share.as_ref().filter(|_| !outcome.was_left);
        let open = || share.and_then(|share| Round::open(&machine, &ticket, share, &meta).ok().flatten());
        let mut opened = open();
        // The round's builds that follow find its sources closed since.
        let closed = opened.as_ref().map_or(&scope.scope, |(round, _)| &round.scope);
        wait_for_admitted(closed, machine.place(), &mut outcome, &mut told.marks_left_ms);
        let folder = if target_dir.is_empty() { jspath::join(Style::native(), &[cwd, "target"]) } else { target_dir.clone() };
        // A tree that cannot be aligned builds as cargo sees it. A member's was aligned for its round.
        // Comparing a large tree is no part of the command's time limit.
        mark_waiting(env);
        let _ = align_sources(cwd, &folder, env);
        clear_waiting(env);
        // One that asked at the same moment may have come into the queue since.
        if opened.is_none() {
            opened = open();
            if let Some((round, _)) = &opened {
                wait_for_admitted(&round.scope, machine.place(), &mut outcome, &mut told.marks_left_ms);
            }
        }
        let (round, call) = opened.unzip();
        granted.round = round;
        more = BuildLog::of_grant(&outcome, waiting_starts, cores, closed_ms);
        note_round(&mut more, granted.round.as_ref());
        goes_on = call.flatten().is_none_or(|call| granted.compile_round(&call));
    } else {
        more = BuildLog::of_grant(&outcome, waiting_starts, cores, closed_ms);
        note_round(&mut more, granted.round.as_ref());
    }
    let exit = if goes_on { granted.run_own() } else { EXIT_NOT_STARTED };
    // A check's or build's output is not read, and cargo exits 101 when it fails; a failing test or program is no failed compile.
    let compile_failed = match granted.seen.error.as_deref() {
        Some(line) => !line.starts_with("error: test failed") && !line.starts_with("error: process didn't"),
        None => exit == CARGO_FAILED && !judged.tests && !judged.runs,
    };
    if exit != 0 && compile_failed && judged.speaks_for_others() {
        edits_first::note_failed_build(&scope.scope, closed_ms, machine.place());
    }
    // A member finds everything compiled, unless its sources changed after all.
    if let Some(crates) = granted.seen.crates.as_ref().filter(|_| granted.round.as_ref().is_some_and(|round| !round.leads)) {
        more["compiled_again"] = (!crates.is_empty()).into();
    }
    log.end(more, &granted.seen, exit);
    exit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build that gave its cores back for an edit asks anew, and its limit must not have run meanwhile.
    #[test]
    fn time_on_edits_of_every_turn_is_out_of_the_limit() {
        let env = Env::from_process();
        let mut told = Told { env: &env, wanted: 1, max_wait_s: 10, since_ms: 0, told: false, marks_left_ms: 0 };
        assert!(told.is_over(10_001, 0) && !told.is_over(10_001, 2));
        told.credit(30_000);
        assert!(!told.is_over(40_000, 0) && told.is_over(40_001, 0));
    }

    #[cfg(windows)]
    #[test]
    fn cargo_spellings_share_one_output_folder() {
        let cwd = r"D:\x";
        for path in ["target/probe", "./target/probe", "D:/x/target"] {
            let args = ["--target-dir".into(), path.into()];
            let target = target_dir_of(&args, &Env::from_process(), "", cwd);
            let reported = if path.starts_with("D:") { path.to_string() } else { format!(r"{cwd}\{path}") };
            assert!(!separate(&reported, &target), "{reported} vs {target}");
            assert!(separate(r"D:\x\objects", &target));
        }
    }
}
