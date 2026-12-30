//! The program of the launchers in `bin/`: it reads its command line, prints the answer and ends with its code.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::Command;

use kit_base::clock::Clock;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::command::{Answer, Call, FAILED, MISUSED};

use crate::commands::{command, COMMANDS};

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The nearest folder above this program that holds the kit's scripts.
fn kit_root() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    let holds = |dir: &&Path| Path::new(&join(&[&dir.to_string_lossy(), "scripts", "t.mjs"])).exists();
    program.ancestors().skip(1).find(holds).map_or_else(String::new, |dir| dir.to_string_lossy().into_owned())
}

/// Runs the JavaScript of a command on the same words and this program's own streams, and says so.
fn hand_over(script: &str, call: &Call) -> i32 {
    let words = call.args.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(" ");
    eprintln!("{script}: \"{words}\" is not in the kit's Rust program yet, so Node runs scripts/{script}.mjs");
    let path = join(&[&call.kit_root, "scripts", &format!("{script}.mjs")]);
    match Command::new("node").arg(path).args(&call.args).status() {
        Ok(status) => status.code().unwrap_or(FAILED),
        Err(why) => {
            eprintln!("{script}: node did not start: {why}");
            FAILED
        }
    }
}

/// Writes a text; a reader that closed early has all it wanted.
fn print(mut to: impl Write, text: &str) -> bool {
    let written = to.write_all(text.as_bytes()).and_then(|()| to.flush());
    written.is_ok() || written.is_err_and(|why| why.kind() == ErrorKind::BrokenPipe)
}

pub fn main(args: Vec<String>) -> i32 {
    let mut words = args.into_iter();
    let name = words.next().unwrap_or_default();
    let Some(run) = command(&name) else {
        eprintln!("usage: kit <{}> …", COMMANDS.map(|(known, _)| known).join("|"));
        return MISUSED;
    };
    let cwd = std::env::current_dir().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
    let call = Call { args: words.collect(), cwd, env: Env::from_process(), kit_root: kit_root(), now_ms: Clock::system().now_ms };
    let Some(Answer { stdout, stderr, code }) = run(&call) else { return hand_over(&name, &call) };
    let is_told = print(std::io::stdout().lock(), &stdout) & print(std::io::stderr().lock(), &stderr);
    if is_told || code != 0 { code } else { FAILED }
}
