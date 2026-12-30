//! The program a command line starts: it has the service answer the line, answers it itself with the same code when no service
//! does, prints the answer and ends with its code.

use std::io::{ErrorKind, Write};
use std::path::Path;

use kit_base::clock::Clock;
use kit_base::detached::pass_on_nothing;
use kit_base::jspath::{self, Style};
use kit_base::start::in_this_console;
use kit_base::Env;
use kit_store::command::{Answer, Call, FAILED};

use crate::command::{ask, Served};

pub struct Front {
    /// The command's name; `scripts/<name>.mjs` answers what the program does not.
    pub name: &'static str,
    /// Answers one line, or `None` when the JavaScript has to; nothing is written then.
    pub run: fn(&Call) -> Option<Answer>,
    /// Whether a line that goes to Node is told.
    pub tells: bool,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The nearest folder above this program that holds the kit's scripts.
fn kit_root() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    let holds = |dir: &&Path| ["t.mjs", "q.mjs"].iter().any(|script| dir.join("scripts").join(script).exists());
    program.ancestors().skip(1).find(holds).map_or_else(String::new, |dir| dir.to_string_lossy().into_owned())
}

/// Writes a text; a reader that closed early has all it wanted.
fn print(mut to: impl Write, text: &str) -> bool {
    let written = to.write_all(text.as_bytes()).and_then(|()| to.flush());
    written.is_ok() || written.is_err_and(|why| why.kind() == ErrorKind::BrokenPipe)
}

fn print_both(answer: &Answer) -> bool {
    print(std::io::stderr().lock(), &answer.stderr) & print(std::io::stdout().lock(), &answer.stdout)
}

impl Front {
    /// Runs the JavaScript of the command on the same words and this program's own streams.
    fn hand_over(&self, call: &Call) -> i32 {
        let name = self.name;
        if self.tells {
            let words = call.args.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(" ");
            eprintln!("{name}: \"{words}\" is not in the kit's Rust program yet, so Node runs scripts/{name}.mjs");
        }
        let script = join(&[&call.kit_root, "scripts", &format!("{name}.mjs")]);
        match in_this_console("node").arg(script).args(&call.args).status() {
            Ok(status) => status.code().unwrap_or(FAILED),
            Err(why) => {
                eprintln!("{name}: node did not start: {why}");
                FAILED
            }
        }
    }

    pub fn main(&self, args: Vec<String>) -> i32 {
        let cwd = std::env::current_dir().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
        let mut call = Call::new(args, cwd, Env::from_process(), kit_root(), Clock::system().now_ms);
        let answer = match ask(self.name, &call) {
            Served::Answered(answer) => Some(answer),
            Served::HandedOver => None,
            Served::Not => {
                pass_on_nothing();
                call.early = Some(|answer| {
                    print_both(answer);
                });
                (self.run)(&call)
            }
            Served::Lost(why) => {
                let name = self.name;
                eprintln!("{name}: the kit's service took this call and its answer was lost ({why}). It may be done: look before you send it again.");
                return FAILED;
            }
        };
        let Some(answer) = answer else { return self.hand_over(&call) };
        if print_both(&answer) || answer.code != 0 { answer.code } else { FAILED }
    }
}
