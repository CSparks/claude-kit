//! One command line of the kit as it was typed, and what it prints. A command reads its folder, variables and time from
//! the call alone, so the program and the resident service answer it with the same code.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::Env;

pub const FAILED: i32 = 1;
pub const MISUSED: i32 = 2;

#[derive(Clone, Debug)]
pub struct Call {
    /// The words after the command's name.
    pub args: Vec<String>,
    /// The caller's folder; a relative path in `args` starts there.
    pub cwd: String,
    pub env: Env,
    pub kit_root: String,
    pub now_ms: i64,
    /// Prints what stands before the command has ended; none where the whole answer is sent at once.
    pub early: Option<fn(&Answer)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

/// Why a command ended before its last line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// It says this on standard error, line end included, and exits with the code.
    Ended { code: i32, said: String },
    /// This is not ported: the caller runs the JavaScript. Nothing has been written.
    HandOver,
}

impl Stop {
    pub fn failed(said: impl std::fmt::Display) -> Stop {
        Stop::Ended { code: FAILED, said: format!("{said}\n") }
    }

    pub fn misused(said: impl std::fmt::Display) -> Stop {
        Stop::Ended { code: MISUSED, said: format!("{said}\n") }
    }
}

/// The words Node reports a failed file call with.
pub fn file_error(why: &io::Error, act: &str, path: &str) -> String {
    let (code, said) = match why.kind() {
        io::ErrorKind::NotFound => ("ENOENT", "no such file or directory".to_string()),
        io::ErrorKind::IsADirectory => ("EISDIR", "illegal operation on a directory".to_string()),
        io::ErrorKind::PermissionDenied if kit_base::local_files::is_dir(path) => return "EISDIR: illegal operation on a directory, read".to_string(),
        io::ErrorKind::PermissionDenied => ("EPERM", "operation not permitted".to_string()),
        _ => return format!("{path}: {why}"),
    };
    format!("{code}: {said}, {act} '{path}'")
}

impl Call {
    pub fn new(args: Vec<String>, cwd: String, env: Env, kit_root: String, now_ms: i64) -> Call {
        Call { args, cwd, env, kit_root, now_ms, early: None }
    }

    /// Prints `out` now where that can be done, so a caller cut off later still has it; `out` keeps what is left to print.
    pub fn tell(&self, out: &mut Answer) {
        if let Some(print) = self.early {
            print(&std::mem::take(out));
        }
    }

    /// A path of the command line, from the caller's folder.
    pub fn resolve(&self, path: &str) -> String {
        jspath::resolve(Style::native(), &self.cwd, &[path])
    }

    /// The text of a file the command line names. One that is not UTF-8 is refused: its letters would be lost unseen.
    pub fn text(&self, path: &str) -> Result<String, String> {
        let full = self.resolve(path);
        let bytes = kit_base::local_files::read(&full).map_err(|why| file_error(&why, "open", &full))?;
        String::from_utf8(bytes).map_err(|_| format!("the file is not UTF-8 text, save it as UTF-8 first: {full}"))
    }
}
