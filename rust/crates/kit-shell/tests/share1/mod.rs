//! The Rust side of the share 1 comparison: each function of `compare/share1.mjs` by the same name, its answer shaped
//! as the JavaScript one.

mod lexing;
mod walking;

use kit_base::Env;
use serde_json::Value;

use crate::common::repo;

pub const SHELLS: [&str; 4] = ["", "bash", "powershell", "cmd"];

pub struct Context {
    pub env: Env,
    pub repo: String,
}

impl Context {
    pub fn new() -> Self {
        let repo = repo().to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR);
        Context { env: Env::from_process(), repo }
    }

    pub fn answer(&self, name: &str, s: &str) -> Value {
        lexing::answer(name, s)
            .or_else(|| walking::answer(self, name, s))
            .unwrap_or_else(|| Value::String(format!("no Rust twin for {name}")))
    }
}

pub fn each(answer: impl Fn(&str) -> Value) -> Value {
    Value::Array(SHELLS.iter().map(|shell| answer(shell)).collect())
}
