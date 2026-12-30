//! `builds --run "<command>"` starts a run and waits for it once; `builds --result <id>` reads one.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

use kit_base::detached::{pass_on_nothing, spawn_in};
use kit_broker::builds::detached_run::runs_dir;
use kit_broker::flags::Flags;
use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::wait_limits::{DEFAULT_TOOL_TIMEOUT_S, DEFAULT_WAIT_S, HARNESS_FOREGROUND_S, TOOL_MARGIN_S};
use kit_build::refusals::unloaded_config_warnings;
use kit_shell::shell_segments::{segments, shell_args};
use kit_store::command::{Answer, Call, MISUSED};

use crate::describe::{describe, missing};
use crate::record::{checkout_of, locate, path_of, wait, Record, RUNNING};
use crate::usage::{command_missing, limit_problem, DEFAULT_LIMIT_S, FORM};
use crate::writer::named;
use crate::{shell, WORKER};

/// The code of a refused call and of one that names no run.
pub const MISSING: i32 = 64;
const FLAG: &str = "--run";
const STAMP_DIGITS: usize = 14;
const TAG_LETTERS: usize = 4;

/// How long the call may wait, so that it ends before the harness moves it to the background.
pub fn wait_window(flags: &Flags) -> f64 {
    let asked = flags.number("timeout").unwrap_or(DEFAULT_WAIT_S as f64);
    let tool = flags.number("tool-timeout").unwrap_or(DEFAULT_TOOL_TIMEOUT_S as f64).min(HARNESS_FOREGROUND_S as f64);
    asked.min((tool - TOOL_MARGIN_S as f64).max(1.0))
}

fn new_id(now_ms: i64) -> String {
    const LETTERS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let stamp: String = iso_string(now_ms).chars().filter(char::is_ascii_digit).take(STAMP_DIGITS).collect();
    let mut rest = RandomState::new().build_hasher().finish();
    let tag: String = std::iter::repeat_with(|| {
        let letter = LETTERS[(rest % LETTERS.len() as u64) as usize];
        rest /= LETTERS.len() as u64;
        char::from(letter)
    })
    .take(TAG_LETTERS)
    .collect();
    format!("run-{stamp}-{tag}")
}

/// What a cargo command in the text would build without the settings of the workspace it reaches into.
fn config_warnings(command: &str, call: &Call) -> Vec<String> {
    let mut cwd = call.cwd.clone();
    let mut said = Vec::new();
    for part in segments(command, "bash").parts {
        let words = shell_args(&part.text);
        match words.first().map(String::as_str) {
            Some("cd") if words.len() > 1 => cwd = kit_base::jspath::resolve(kit_base::jspath::Style::native(), &cwd, &[&words[1]]),
            Some("cargo" | "cargo.exe") => said.extend(unloaded_config_warnings(&words[1..], &cwd, &call.env)),
            _ => {}
        }
    }
    said
}

fn new_record(call: &Call, flags: &Flags, command: &str, writer: &str) -> Record {
    let root = checkout_of(&call.cwd, &call.env);
    let id = new_id(call.now_ms);
    let out = flags.value("out").filter(|out| !out.is_empty()).map_or_else(|| crate::record::join(&[&runs_dir(&root), &format!("{id}.log")]), |out| call.resolve(out));
    let why = flags.value("why").unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let mut record = Record::default();
    for (key, text) in [("id", id.as_str()), ("command", command), ("cwd", &call.resolve(".")), ("root", &root), ("out", &out), ("writer", writer)] {
        record.set(key, text);
    }
    record.set("limitS", flags.number("limit").map_or(DEFAULT_LIMIT_S, |seconds| seconds as i64));
    if !why.is_empty() {
        record.set("why", why);
    }
    record.set("windowS", wait_window(flags) as i64);
    record.set("status", RUNNING);
    record.set("startedAt", iso_string(call.now_ms));
    record
}

/// Writes the record and starts the process that carries the run out.
fn launch(call: &Call, record: &Record) -> std::io::Result<()> {
    let root = record.text("root");
    std::fs::create_dir_all(runs_dir(root))?;
    if let Some(folder) = std::path::Path::new(record.text("out")).parent() {
        std::fs::create_dir_all(folder)?;
    }
    let path = path_of(root, record.text("id"));
    record.write(&path)?;
    // The pipes of the caller's shell would stay open for as long as the run lives, and the caller would wait for them.
    pass_on_nothing();
    let program = std::env::current_exe()?;
    spawn_in(record.text("cwd"), &program.to_string_lossy(), &["builds", WORKER, &path], &call.env).map(drop)
}

/// What the run came to within the wait, and the exit code that says so: its own once it ended.
fn outcome(record: &Record) -> Answer {
    let code = if record.is_running() { MISUSED } else { record.whole("exit") as i32 };
    Answer { stdout: format!("{}\n", describe(record, crate::now_ms())), stderr: String::new(), code }
}

fn refused(why: &str) -> Answer {
    Answer { stdout: String::new(), stderr: format!("{why}\n"), code: MISSING }
}

pub fn start(call: &Call, flags: &Flags) -> Answer {
    let Some(command) = flags.value("run") else { return refused(&command_missing()) };
    if shell::program(&call.env).is_none() {
        return refused(shell::BASH_MISSING);
    }
    if let Some(why) = limit_problem(flags.value("limit"), flags.value("why").unwrap_or("")) {
        return refused(&format!("builds --run: {why}.\n  form: {FORM} [--limit <s> --why \"<reason>\"]"));
    }
    let writer = match named(FLAG, command, &call.env) {
        Ok(writer) => writer,
        Err(why) => return refused(&why),
    };
    let warnings: String = config_warnings(command, call).iter().map(|line| format!("{line}\n")).collect();
    call.tell(&mut Answer { stderr: warnings.clone(), ..Answer::default() });
    let stderr = if call.early.is_some() { String::new() } else { warnings };
    let record = new_record(call, flags, command, &writer);
    let (root, id) = (record.text("root"), record.text("id"));
    if let Err(why) = launch(call, &record) {
        return refused(&format!("builds --run: run {id} could not be started: {why}"));
    }
    let ended = match wait(root, id, Duration::from_secs_f64(wait_window(flags))) {
        Some(record) => outcome(&record),
        None => Answer {
            stdout: format!("builds --run: the record of run {id} could not be read after the launch ({}); the run may be going: read it once with `builds --result {id}`.\n", path_of(root, id)),
            stderr: String::new(),
            code: MISUSED,
        },
    };
    Answer { stderr, ..ended }
}

pub fn result(call: &Call, id: &str) -> Answer {
    match locate(&call.cwd, id, &call.env) {
        Ok(record) => outcome(&record),
        Err(roots) => Answer { stdout: format!("{}\n", missing("--result", id, &roots)), stderr: String::new(), code: MISSING },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_waits_less_than_the_harness_gives_it() {
        let window = |line: &str| wait_window(&Flags::of(&line.split(' ').map(str::to_string).collect::<Vec<_>>()));
        assert_eq!(["--timeout 170 --tool-timeout 180", "--run x", "--timeout 500 --tool-timeout 600", "--timeout 60 --tool-timeout 5"].map(window), [170.0, 100.0, 170.0, 1.0]);
    }

    #[test]
    fn two_runs_of_one_moment_have_their_own_ids() {
        let (one, two) = (new_id(1_767_225_600_000), new_id(1_767_225_600_000));
        assert!(one.starts_with("run-20260101000000-") && one.len() == two.len() && one != two, "{one} {two}");
    }
}
