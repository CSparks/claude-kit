//! `build-sweep`: `[root...] [--dry-run] [--walk]`, one full pass; `--nightly`, the daily job, a full pass that looks for new
//! build folders first; `--check`, only drives past a limit; `--after-build <folder>`, the same once that build folder is on
//! record. `--json` gives the receipt whole. `--status` reads out what the drives hold, `--install` and `--uninstall` set the
//! daily job up and take it away.
//!
//! The roots are, when none is named, the folder most registered projects lie in and each project outside it.

use std::io::Write;

use kit_base::jstext;
use kit_base::quiet_work::step_back;
use kit_broker::builds::receipt::sweep_home;
use kit_store::command::{Answer, Call, FAILED};
use serde_json::Value;

use crate::discover::build_dir_at;
use crate::holds::{holds_path, read_holds};
use crate::ledger::Ledger;
use crate::machine::Machine;
use crate::readout::status_lines;
use crate::roots::{excluded_roots, scan_roots};
use crate::spared::Spared;
use crate::stat::join;
use crate::survey::Scope;
use crate::sweep::{sweep, Wish};
use crate::task;
use crate::told::receipt_lines;

pub const AFTER_BUILD: &str = "--after-build";
pub const CHECK: &str = "--check";
pub const NIGHTLY: &str = "--nightly";
pub const USAGE: &str = "[root...] [--dry-run] [--walk] [--json], --nightly, --check, --after-build <folder>, --status, --install or --uninstall";
const LOG: &str = "build-sweep.log";
/// One minute under the five a routine run may take: the folder in hand is finished after it.
const TIME_LIMIT_MS: f64 = 240_000.0;
/// How long a build waits for room.
const BEFORE_BUILD_MS: f64 = 60_000.0;

/// What a line asks for beside a sweep.
#[derive(Clone, Copy)]
enum Other {
    Status,
    Install,
    Uninstall,
}

#[derive(Default)]
struct Line {
    other: Option<Other>,
    roots: Vec<String>,
    built: Option<String>,
    is_check: bool,
    is_nightly: bool,
    dry_run: bool,
    walk: bool,
    json: bool,
}

fn line(call: &Call) -> Option<Line> {
    let mut line = Line::default();
    let mut words = call.args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            AFTER_BUILD => line.built = Some(words.next().filter(|dir| !dir.is_empty())?.clone()),
            CHECK => line.is_check = true,
            NIGHTLY => line.is_nightly = true,
            "--dry-run" => line.dry_run = true,
            "--walk" => line.walk = true,
            "--json" => line.json = true,
            "--status" => line.other = Some(Other::Status),
            "--install" => line.other = Some(Other::Install),
            "--uninstall" => line.other = Some(Other::Uninstall),
            other if other.starts_with('-') => return None,
            root => line.roots.push(call.resolve(root)),
        }
    }
    Some(line)
}

/// Whether a line is one the shim sends: nobody waits for it and nobody reads its receipt.
pub fn is_unattended(args: &[String]) -> bool {
    !args.iter().any(|arg| arg == "--json") && args.iter().any(|arg| arg == AFTER_BUILD || arg == CHECK)
}

/// Records the folder a build wrote into; false when it is no build folder of cargo's or the kit stays out of it.
pub fn record_build(call: &Call, target: &str) -> bool {
    let target = call.resolve(target);
    let spared = Spared::new(&excluded_roots(&call.env), Vec::new(), &call.cwd);
    let is_ours = !spared.excludes_path(&target) && build_dir_at(&target).is_some_and(|build| build.cargo);
    if is_ours {
        Ledger::of(&call.env).remember_folder(&target);
    }
    is_ours
}

/// One line of the log, without the list of every path.
fn log(call: &Call, receipt: &Value) {
    let mut line = receipt.clone();
    for drive in line["drives"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        drive.shift_remove("items");
    }
    let home = sweep_home(&call.env);
    let opened = std::fs::create_dir_all(&home).and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(join(&home, LOG)));
    // The log is best-effort.
    let _ = opened.and_then(|mut file| file.write_all(format!("{}\n", jstext::to_json(&line)).as_bytes()));
}

fn said(lines: &[String]) -> Answer {
    Answer { stdout: format!("{}\n", lines.join("\n")), ..Answer::default() }
}

fn failed(why: &str) -> Answer {
    Answer { stderr: format!("{why}\n"), code: FAILED, ..Answer::default() }
}

/// Carries the line out here and now, `None` for a line that is none of its own ([`USAGE`]).
pub fn run(call: &Call) -> Option<Answer> {
    let line = line(call)?;
    let done = match line.other {
        None => run_sweep(call, line),
        Some(Other::Status) => Ok(said(&status_lines(&call.cwd, &call.env))),
        Some(Other::Install) => task::install(&call.cwd, &call.env).map(|what| said(&[what])),
        Some(Other::Uninstall) => task::uninstall(&call.cwd, &call.env).map(|what| said(&[what])),
    };
    Some(done.unwrap_or_else(|why| failed(&why)))
}

/// The receipt of a run over `roots`, logged when it took something or looked for unused folders.
fn swept(call: &Call, roots: Vec<String>, wish: &Wish) -> Result<Value, String> {
    let holds = read_holds(&holds_path(&call.env)).map_err(|why| format!("build-sweep: nothing is swept while the hold list cannot be read ({why})"))?;
    let scope = Scope { roots, spared: Spared::new(&excluded_roots(&call.env), holds, &call.cwd) };
    let receipt = sweep(&scope, wish, &Machine { env: &call.env, cwd: &call.cwd })?;
    if !wish.dry_run && receipt["busy"] != true && (wish.idle || receipt["removed"] != 0) {
        log(call, &receipt);
    }
    Ok(receipt)
}

/// Clears the least recently used output of `drive` here and now, for a build that waits for the room. An error means that
/// nothing more could be cleared.
pub fn clear_drive(call: &Call, drive: &str) -> Result<(), String> {
    let wish = Wish { trigger: "before-build", idle: false, walk: false, dry_run: false, limit_ms: BEFORE_BUILD_MS, drive: Some(drive) };
    swept(call, scan_roots(&call.env, &call.cwd), &wish).map(|_| ())
}

fn run_sweep(call: &Call, line: Line) -> Result<Answer, String> {
    if line.built.as_ref().is_some_and(|target| !record_build(call, target)) {
        return Ok(Answer::default());
    }
    let roots = if line.roots.is_empty() { scan_roots(&call.env, &call.cwd) } else { line.roots };
    if roots.is_empty() {
        return Err("build-sweep: no root given and the registry has no projects".to_string());
    }
    let (trigger, idle, walk) = match (&line.built, line.is_check, line.is_nightly) {
        (Some(_), _, _) => ("after-build", false, false),
        (None, true, _) => ("check", false, false),
        (None, false, true) => ("nightly", true, true),
        (None, false, false) => ("manual", true, line.walk),
    };
    if trigger != "manual" {
        step_back();
    }
    let wish = Wish { trigger, idle, walk, dry_run: line.dry_run, limit_ms: TIME_LIMIT_MS, drive: None };
    let receipt = swept(call, roots, &wish)?;
    Ok(match (line.json, is_unattended(&call.args)) {
        (true, _) => said(&[jstext::to_json(&receipt)]),
        (false, true) => Answer::default(),
        (false, false) => said(&receipt_lines(&receipt)),
    })
}

/// The build folder a command line of the shim's names, whatever its spelling.
pub fn built_folder(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|arg| arg == AFTER_BUILD)?;
    args.get(at + 1).map(String::as_str)
}
