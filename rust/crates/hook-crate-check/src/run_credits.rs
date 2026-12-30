//! What a broker run (`builds --run`) proves about the crates it compiled (hooks/lib/run-credits.mjs, KIT-T1663). The
//! run's record, not its output, says what ran and how it ended.

use std::fs;
use std::time::UNIX_EPOCH;

use hook_core::Call;
use hook_file_rules::crate_checks::{cargo_compiles, error_files, exit_covers_every_compile, outcome_failed, CheckRecord};
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::builds::build_run::find_real;
use kit_broker::slots::cargo_scope_dirs::compiled_scope;
use kit_broker::slots::iso_time::date_parse;
use kit_shell::shell_cwd::command_cwd;
use kit_store::tool_writes::same_writer_id;
use serde_json::Value;

const LIVE_LIMITS: f64 = 2.0;
const MS_PER_SECOND: f64 = 1000.0;
const RUNS_NEWEST: usize = 80;

/// The crate folders a compile with `args` in `cwd` covers. Starts cargo's own metadata read when it has none cached.
pub fn scope_of(call: &Call, args: &[String], cwd: &str) -> Vec<String> {
    let cargo = find_real("cargo", &call.env, &call.kit_root, cwd).unwrap_or_else(|| "cargo".to_string());
    compiled_scope(args, cwd, &cargo, &call.env).scope.into_iter().filter(|held| !held.starts_with('!')).collect()
}

/// The scopes of every compile of a command, each from the folder its segment runs in, each folder once.
pub fn scopes_of(call: &Call, command: &str, start: &str, shell: &str) -> Vec<String> {
    let mut scope: Vec<String> = Vec::new();
    for compile in cargo_compiles(command) {
        for held in scope_of(call, &compile.args, &command_cwd(command, start, Some(compile.at), shell, &call.env)) {
            if !scope.contains(&held) {
                scope.push(held);
            }
        }
    }
    scope
}

fn text<'a>(record: &'a Value, key: &str) -> &'a str {
    record[key].as_str().unwrap_or("")
}

fn compile_credit(call: &Call, record: &Value, pipefail: bool) -> Option<CheckRecord> {
    let command = text(record, "command");
    if !exit_covers_every_compile(command, pipefail) || cargo_compiles(command).is_empty() {
        return None;
    }
    let ts = date_parse(text(record, "startedAt")).unwrap_or(0);
    Some(CheckRecord { ok: true, scope: scopes_of(call, command, text(record, "cwd"), ""), ts, ..CheckRecord::default() })
}

/// The credit of a run that ended green over every compile in its command; its time is when the run started.
pub fn run_credit(call: &Call, record: &Value) -> Option<CheckRecord> {
    if text(record, "status") != "ended" || record["exit"].as_i64() != Some(0) {
        return None;
    }
    let credit = compile_credit(call, record, record["pipefail"].as_bool() == Some(true))?;
    // Only an ended run vouches for other writers; one with no start time says nothing of when its compile began.
    Some(CheckRecord { from: (credit.ts > 0).then_some(credit.ts), ..credit })
}

/// A run that ended on a compile error: the command it ran, where, and the output it saved.
pub struct RunFailure {
    pub command: String,
    pub cwd: String,
    pub output: String,
}

/// `None` for any other end, and for a run whose failing file was written after its compile began: the errors are about
/// sources that are gone.
pub fn run_failure(record: &Value) -> Option<RunFailure> {
    let (command, cwd) = (text(record, "command"), text(record, "cwd"));
    let compiles = cargo_compiles(command);
    if text(record, "status") != "ended" || record["exit"].as_i64() == Some(0) || compiles.is_empty() {
        return None;
    }
    let output = String::from_utf8_lossy(&local_files::read(text(record, "out")).ok()?).into_owned();
    if !outcome_failed(&output, compiles.iter().all(|c| c.compile_only)) {
        return None;
    }
    let waited_ms = record["waitedS"].as_i64().unwrap_or(0) * MS_PER_SECOND as i64;
    let began = date_parse(text(record, "startedAt"))? + waited_ms;
    let written = |file: &String| local_files::metadata(file).and_then(|m| m.modified()).ok();
    let written_ms = error_files(&output, cwd).first().and_then(written).and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    if written_ms.is_some_and(|at| at.as_millis() as i64 > began) {
        return None;
    }
    Some(RunFailure { command: command.to_string(), cwd: cwd.to_string(), output })
}

/// The compiles of a run still going: a writer that stops with its check in flight is not told it ran none.
fn live_credit(call: &Call, record: &Value) -> Option<CheckRecord> {
    if text(record, "status") != "running" {
        return None;
    }
    let started = date_parse(text(record, "startedAt"))?;
    let limit = record["limitS"].as_f64().unwrap_or(f64::NAN) * MS_PER_SECOND * LIVE_LIMITS;
    if (call.clock.now_ms - started) as f64 > limit {
        return None;
    }
    // The run's shell sets pipefail, so a pipe joins like `&&`.
    compile_credit(call, record, true)
}

fn writer_runs(trees: &[String], writer: &str) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for tree in trees {
        let dir = jspath::join(Style::native(), &[tree, "target", "broker", "runs"]);
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.retain(|n| n.starts_with("run-") && n.ends_with(".json"));
        names.sort();
        for name in &names[names.len().saturating_sub(RUNS_NEWEST)..] {
            let file = jspath::join(Style::native(), &[&dir, name]);
            let record = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            let mine = record.filter(|r| !text(r, "writer").is_empty() && same_writer_id(text(r, "writer"), writer));
            found.extend(mine.map(|r| (file, r)));
        }
    }
    found
}

/// The record files of `writer`'s runs still going.
pub fn live_run_files(call: &Call, trees: &[String], writer: &str) -> Vec<String> {
    writer_runs(trees, writer).into_iter().filter(|(_, r)| live_credit(call, r).is_some()).map(|(file, _)| file).collect()
}

/// The ended and the live credits of every run `writer` started under `trees`.
pub fn writer_credits(call: &Call, trees: &[String], writer: &str) -> (Vec<CheckRecord>, Vec<CheckRecord>) {
    let records = writer_runs(trees, writer);
    let owned = |credit: CheckRecord| CheckRecord { writer: writer.to_string(), ..credit };
    let ended = records.iter().filter_map(|(_, r)| run_credit(call, r).map(owned)).collect();
    let live = records.iter().filter_map(|(_, r)| live_credit(call, r).map(owned)).collect();
    (ended, live)
}
