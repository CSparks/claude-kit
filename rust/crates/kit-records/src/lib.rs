//! The commands that keep small records: verdicts on hook blocks (`gate-strictness`), the maintainer's questions and their
//! answers (`asked`), the claims writers hold on files (`claims`) and a project's recurring reminders (`rem`). Each answers
//! one command line.

pub mod asked;
pub mod claims;
pub mod gate_strictness;
pub mod rem;

use kit_store::command::Answer;

fn said(text: &str) -> Answer {
    Answer { stdout: format!("{text}\n"), ..Answer::default() }
}

fn refused(code: i32, text: &str) -> Answer {
    Answer { stderr: format!("{text}\n"), code, ..Answer::default() }
}
