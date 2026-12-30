//! The commands that work on the source files of a checkout: `move-lines` moves lines into other files, `restore-tree` puts
//! folders back to a revision, `duplicates` looks for copied code. Each answers one command line.

pub mod duplicates;
pub mod move_lines;
mod on_disk;
pub mod restore_tree;

use kit_store::command::Answer;

fn said(text: String) -> Answer {
    Answer { stdout: text, ..Answer::default() }
}

fn refused(code: i32, text: String) -> Answer {
    Answer { stderr: text, code, ..Answer::default() }
}
