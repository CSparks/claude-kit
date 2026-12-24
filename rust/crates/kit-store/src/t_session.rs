//! Writes the resume anchor `.ai/SESSION.md` (scripts/t-session.mjs). Errors carry the JavaScript's message text.

use kit_base::Env;

pub struct WriteOptions {
    pub append: bool,
    pub replace: bool,
    pub from_file: bool,
    pub now_ms: i64,
    /// False skips the copy of the previous anchor.
    pub backup: bool,
}

#[derive(Clone, Debug)]
pub struct Written {
    pub path: String,
    pub lines: usize,
    pub backup: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Edited {
    pub path: String,
    pub changed: usize,
    pub backup: Option<String>,
}

pub enum Edit<'a> {
    Fix { old: &'a str, new: &'a str },
    Drop(&'a str),
}

pub fn write_session(root: &str, text: &str, options: &WriteOptions, env: &Env) -> Result<Written, String> {
    todo!()
}

pub fn edit_session(root: &str, edit: &Edit, all: bool, now_ms: i64, env: &Env) -> Result<Edited, String> {
    todo!()
}
