//! Which rules of tier 2 a session or one of its agents was shown, and whether a hook refused it since. One small file for
//! each in the private state folder; one that cannot be kept costs a second showing.

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::private_dir::{private_dir, read_private, write_replacing};
use kit_base::{jstext, Env};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

const FOLDER: &str = "rules-shown";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub rules: Vec<String>,
    /// A hook refused a call and its rules are yet to be shown.
    pub refused: bool,
}

/// The folder and the file of one reader; `agent` is "" for the main session.
fn place(env: &Env, session: &str, agent: &str) -> Option<(String, String)> {
    // A relative home would put the folder under whatever directory the process runs in.
    if session.is_empty() || !is_local(&env.home_dir(), Style::native()) {
        return None;
    }
    let digest: String = Sha1::digest(format!("{session}\0{agent}").as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();
    let dir = private_dir(FOLDER, env);
    (!dir.is_empty()).then(|| (dir, format!("{digest}.json")))
}

impl Shown {
    pub fn read(env: &Env, session: &str, agent: &str) -> Shown {
        let held = place(env, session, agent).map(|(dir, name)| read_private(&jspath::join(Style::native(), &[&dir, &name])));
        let held: Value = held.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let rules = held["rules"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        Shown { rules, refused: held["refused"] == true }
    }

    pub fn keep(&self, env: &Env, session: &str, agent: &str) {
        if let Some((dir, name)) = place(env, session, agent).filter(|_| !is_gate_dry_run(env)) {
            write_replacing(&dir, &name, &jstext::to_json(&json!({ "rules": self.rules, "refused": self.refused })));
        }
    }
}

/// A hook refused a call of this reader.
pub fn note_refusal(env: &Env, session: &str, agent: &str) {
    let shown = Shown::read(env, session, agent);
    if !shown.refused {
        Shown { refused: true, ..shown }.keep(env, session, agent);
    }
}

/// What the main session was shown is no longer in its context.
pub fn forget(env: &Env, session: &str) {
    if Shown::read(env, session, "") != Shown::default() {
        Shown::default().keep(env, session, "");
    }
}
