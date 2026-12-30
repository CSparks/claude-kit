//! The commands that keep the machine's small records: verdicts on hook blocks (`gate-strictness`), the maintainer's questions
//! and their answers (`asked`), and the claims writers hold on files (`claims`). Each answers one command line.

pub mod asked;
pub mod claims;
pub mod gate_strictness;

use kit_store::command::Answer;

fn said(text: &str) -> Answer {
    Answer { stdout: format!("{text}\n"), ..Answer::default() }
}

fn refused(code: i32, text: &str) -> Answer {
    Answer { stderr: format!("{text}\n"), code, ..Answer::default() }
}
