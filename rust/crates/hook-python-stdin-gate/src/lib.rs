//! PreToolUse (Bash|PowerShell): refuses a python command that reads its program from an empty or absent stdin, which
//! hangs the shell on Windows (hooks/python-stdin-gate.mjs).

use hook_core::{Answer, Call, Check, Verdict};
use hook_file_rules::python_stdin::{is_store_python, python_stdin_command, Reason};
use kit_store::exclusions::exclude_footer;

pub const CHECK: &dyn Check = &PythonStdinGate;

const CHECK_ID: &str = "python-stdin";

pub struct PythonStdinGate;

fn why(reason: Reason) -> &'static str {
    match reason {
        Reason::EmptyHeredoc => "its heredoc has no body (bash hands python /dev/null, which Windows sees as NUL): CPython 3.14 starts its REPL and spins a full CPU core forever",
        Reason::NoStdin => "it reads its program from stdin and nothing feeds it (no `<`, heredoc or pipe): it blocks forever on the tool's stdin pipe",
        Reason::StoreStub => "it is the Microsoft Store stub, which never returns when fed stdin",
    }
}

/// Every python leader holds `py`; most commands hold none and are not read.
fn may_name_python(command: &str) -> bool {
    command.as_bytes().windows(2).any(|pair| pair.eq_ignore_ascii_case(b"py"))
}

impl Check for PythonStdinGate {
    fn name(&self) -> &'static str {
        "python-stdin-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !may_name_python(command) {
            return Ok(Answer::pass());
        }
        let is_stub = |name: &str| is_store_python(name, &call.cwd, &call.env);
        let Some(found) = python_stdin_command(command, &is_stub, call.env.is_windows()) else {
            return Ok(Answer::pass());
        };
        Ok(Answer::refuse(format!(
            "\nBLOCKED: `{}` would hang this shell: {}.\n  Use node instead:  node -e \"<code>\"   or write the script to a file and run  node file.mjs\n  (python with a script file, `-c`, or a non-empty heredoc/pipe is fine.)\n{}",
            found.name,
            why(found.reason),
            exclude_footer(CHECK_ID, &call.transcript())
        )))
    }
}

#[cfg(test)]
mod tests;
