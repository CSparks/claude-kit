//! `kit-build run-copy <program> <args...>`: runs a copy of a built program, so the built file stays free for the next link.
//! Windows keeps the file of a running program locked.
//!
//! The copy lies beside the program, for the same libraries and paths relative to it, and is deleted when it ends. A killed
//! run leaves its copy to the next one. The answer is the program's own exit code.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kit_base::start::in_this_console;
use kit_broker::build_probes::COPY_MARK;

use crate::child::{exit_code, outlive_interrupts};
use crate::entry::{EXIT_NOT_STARTED, RUN_COPY};
use crate::priority;

/// The CPU priority the program gets in place of the build's lowered one, as Node numbers it.
pub const PROGRAM_PRIORITY_ENV: &str = "CLAUDE_KIT_RUN_PRIORITY";
const RADIX: u128 = 36;

fn base36(mut number: u128) -> String {
    let mut digits = Vec::new();
    while number > 0 || digits.is_empty() {
        digits.extend(char::from_digit((number % RADIX) as u32, RADIX as u32));
        number /= RADIX;
    }
    digits.iter().rev().collect()
}

/// `<name>.kitrun-<process>-<time>.<extension>` beside the program.
fn copy_path(program: &Path) -> PathBuf {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis());
    let mut name = program.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("{COPY_MARK}{}-{}", std::process::id(), base36(time)));
    if let Some(extension) = program.extension() {
        name.push(".");
        name.push(extension);
    }
    program.with_file_name(name)
}

/// Windows refuses the delete of a copy that still runs.
fn remove_left_copies(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().contains(COPY_MARK) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn run(program: &Path, args: &[OsString]) -> i32 {
    let mut command = in_this_console(program);
    command.args(args).env_remove(PROGRAM_PRIORITY_ENV);
    outlive_interrupts();
    command.status().map_or(EXIT_NOT_STARTED, exit_code)
}

/// Answers a command line that begins with the word, `None` for any other.
pub fn answer(args: &[OsString]) -> Option<i32> {
    let (word, rest) = args.split_first()?;
    if word != RUN_COPY {
        return None;
    }
    let Some((program, args)) = rest.split_first() else { return Some(EXIT_NOT_STARTED) };
    let program = Path::new(program);
    // The program is started at the priority of its starter.
    if let Some(handed) = std::env::var(PROGRAM_PRIORITY_ENV).ok().and_then(|number| number.trim().parse().ok()) {
        priority::take(handed);
    }
    remove_left_copies(program.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let copy = copy_path(program);
    if std::fs::copy(program, &copy).is_err() {
        let _ = std::fs::remove_file(&copy);
        return Some(run(program, args));
    }
    let code = run(&copy, args);
    let _ = std::fs::remove_file(&copy);
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_the_old_runner_wrote_it() {
        assert_eq!((base36(0), base36(35), base36(36)), ("0".to_string(), "z".to_string(), "10".to_string()));
        let time = 1_767_139_200_000;
        assert_eq!(u128::from_str_radix(&base36(time), 36), Ok(time));
    }
}
