//! Who started a build, as its hold names it (scripts/broker/build-origin.mjs).

use kit_base::Env;

const SESSION_ENVS: [&str; 2] = ["CLAUDE_SESSION_ID", "CLAUDE_CODE_SESSION_ID"];
const SESSION_CHARS: usize = 8;

/// `CLAUDE_KIT_HOLD_BY` overrides.
pub fn started_by(env: &Env) -> String {
    if let Some(named) = env.non_empty("CLAUDE_KIT_HOLD_BY") {
        return named.to_string();
    }
    match SESSION_ENVS.iter().find_map(|name| env.non_empty(name)) {
        Some(session) => format!("session {}", session.chars().take(SESSION_CHARS).collect::<String>()),
        None => "a terminal or tool (no session id)".to_string(),
    }
}
