//! The Rust side of the share 4 comparison, its answers shaped as share4.mjs gives them.

use kit_base::Env;
use kit_shell::hits::git_calls::{commit_call, git_calls, GitCall};
use serde_json::{json, Value};

const SHELLS: [&str; 3] = ["", "bash", "powershell"];

fn each(answer: impl Fn(&str) -> Value) -> Value {
    Value::Array(SHELLS.iter().map(|shell| answer(shell)).collect())
}

fn call(found: &GitCall) -> Value {
    let options: Vec<Value> = found.options.iter().map(|o| json!({ "flag": o.flag, "value": o.value })).collect();
    json!({
        "sub": found.sub, "args": found.args, "options": options, "dir": found.dir,
        "explicitDir": found.explicit_dir, "unparsed": found.unparsed,
    })
}

pub struct Context {
    env: Env,
    repo: String,
}

impl Context {
    pub fn new() -> Context {
        Context { env: Env::from_process(), repo: crate::common::repo().to_string_lossy().into_owned() }
    }

    pub fn answer(&self, name: &str, s: &str) -> Value {
        let env = &self.env;
        match name {
            "gitCalls" => each(|shell| Value::Array(git_calls(s, shell, &self.repo, env).calls.iter().map(call).collect())),
            "commitCall" => {
                each(|shell| commit_call(s, shell, &self.repo, env).as_ref().map_or(Value::Null, call))
            }
            other => panic!("no Rust twin for {other}"),
        }
    }
}
