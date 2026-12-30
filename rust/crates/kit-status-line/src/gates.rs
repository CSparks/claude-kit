//! Whether no check of the kit runs in a session. The kit is heard from at a session's start and at each prompt, but the line
//! is first drawn before either, and an idle session draws none. So a missing or old mark means nothing until the session has
//! had an answer, which a prompt comes before.

use std::fs;
use std::time::Duration;

use kit_base::excluded_trees::{excluded_root, excluded_roots};
use kit_base::served_mark::{self, age, is_heard};
use kit_base::Env;
use serde_json::Value;

use crate::join;
use crate::session::Session;

/// A resumed session can show new API time before its start is heard of.
const SETTLES: Duration = Duration::from_secs(10);
const REGISTRY: &str = "claude-kit-projects.json";

fn is_excluded(input: &Value, env: &Env) -> bool {
    let path = env.non_empty("CLAUDE_KIT_REGISTRY").map_or_else(|| join(&[&served_mark::claude_home(env), REGISTRY]), str::to_string);
    let registry: Value = fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let cwd = input["workspace"]["current_dir"].as_str().or(input["cwd"].as_str()).unwrap_or("");
    excluded_root(cwd, &excluded_roots(&registry), cwd).is_some()
}

pub fn are_off(input: &Value, session: &Session, env: &Env) -> bool {
    // Its time is that of the first answer with no mark.
    let unheard = format!("{}.unheard", session.file);
    if is_heard(&served_mark::dir(env), &session.id) {
        let _ = fs::remove_file(unheard);
        return false;
    }
    if session.was_heard && age(&unheard).is_none() {
        let _ = fs::write(&unheard, "");
    }
    age(&unheard).is_some_and(|age| age >= SETTLES) && !is_excluded(input, env)
}
