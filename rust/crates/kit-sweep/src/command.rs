//! `build-sweep`: `[root...] [--dry-run] [--walk] --json`, one full pass; `--check`, only drives past a limit; `--after-build
//! <folder>`, the same once that build folder is on record. Any other line is the JavaScript's (scripts/build-sweep.mjs).
//!
//! The roots are, when none is named, the folder most registered projects lie in and each project outside it.

use std::io::Write;

use kit_base::jstext;
use kit_broker::builds::receipt::sweep_home;
use kit_store::command::{Answer, Call, FAILED};
use serde_json::Value;

use crate::discover::build_dir_at;
use crate::holds::{holds_path, read_holds};
use crate::ledger::Ledger;
use crate::machine::Machine;
use crate::roots::{excluded_roots, scan_roots};
use crate::spared::Spared;
use crate::stat::join;
use crate::survey::Scope;
use crate::sweep::{sweep, Wish};

pub const AFTER_BUILD: &str = "--after-build";
pub const CHECK: &str = "--check";
const LOG: &str = "build-sweep.log";
/// One minute under the five a routine run may take: the folder in hand is finished after it.
const TIME_LIMIT_MS: f64 = 240_000.0;

#[derive(Default)]
struct Line {
    roots: Vec<String>,
    built: Option<String>,
    is_check: bool,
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
            "--dry-run" => line.dry_run = true,
            "--walk" => line.walk = true,
            "--json" => line.json = true,
            other if other.starts_with('-') => return None,
            root => line.roots.push(call.resolve(root)),
        }
    }
    (line.json || line.is_check || line.built.is_some()).then_some(line)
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

/// Carries the line out here and now, `None` when the JavaScript has to.
pub fn run(call: &Call) -> Option<Answer> {
    let line = line(call)?;
    if line.built.as_ref().is_some_and(|target| !record_build(call, target)) {
        return Some(Answer::default());
    }
    let failed = |why: &str| Some(Answer { stderr: format!("{why}\n"), code: FAILED, ..Answer::default() });
    let roots = if line.roots.is_empty() { scan_roots(&call.env, &call.cwd) } else { line.roots };
    if roots.is_empty() {
        return failed("build-sweep: no root given and the registry has no projects");
    }
    let (trigger, idle) = match (&line.built, line.is_check) {
        (Some(_), _) => ("after-build", false),
        (None, true) => ("check", false),
        _ => ("manual", true),
    };
    let wish = Wish { trigger, idle, walk: idle && line.walk, dry_run: line.dry_run, limit_ms: TIME_LIMIT_MS };
    let holds = match read_holds(&holds_path(&call.env)) {
        Ok(holds) => holds,
        Err(why) => return failed(&format!("build-sweep: nothing is swept while the hold list cannot be read ({why})")),
    };
    let scope = Scope { roots, spared: Spared::new(&excluded_roots(&call.env), holds, &call.cwd) };
    let receipt = match sweep(&scope, &wish, &Machine { env: &call.env, cwd: &call.cwd }) {
        Ok(receipt) => receipt,
        Err(why) => return failed(&why),
    };
    if !line.dry_run && receipt["busy"] != true && (idle || receipt["removed"] != 0) {
        log(call, &receipt);
    }
    let stdout = if line.json { format!("{}\n", jstext::to_json(&receipt)) } else { String::new() };
    Some(Answer { stdout, ..Answer::default() })
}

/// The build folder a command line of the shim's names, whatever its spelling.
pub fn built_folder(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|arg| arg == AFTER_BUILD)?;
    args.get(at + 1).map(String::as_str)
}
