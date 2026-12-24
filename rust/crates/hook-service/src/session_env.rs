//! The environment of the session an event came from. The service was started by some other session, so nothing that can
//! differ between sessions is taken from its own environment: those names come with the request or are absent.

use kit_base::Env;
use serde_json::{Map, Value};

/// A name of a session, or one that steers git, node or a command line tool for one session.
const SESSION_BOUND: [&str; 10] = ["CLAUDE", "ANTHROPIC", "CODEX", "PLUGIN_ROOT", "KIT_", "RG_", "GIT_", "GH_", "NODE_", "CDPATH"];

fn is_session_bound(name: &str) -> bool {
    let name = name.to_uppercase();
    SESSION_BOUND.iter().any(|start| name.starts_with(start))
}

/// `machine` is the service's own environment; `sent` holds a text for a set name and null for one that is not set.
pub fn session_env(machine: &Env, sent: &Map<String, Value>) -> Env {
    let mut env = Env::empty(machine.is_windows());
    for (name, value) in machine.iter().filter(|(name, _)| !is_session_bound(name)) {
        env.set(name, value);
    }
    for (name, value) in sent {
        match value.as_str() {
            Some(text) => env.set(name, text),
            None => env.remove(name),
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nothing_of_the_starting_session_reaches_another() {
        let machine = Env::from_pairs([("PATH", "/bin"), ("CLAUDE_CODE_SESSION_ID", "first"), ("CLAUDE_KIT_LIVE", "1"), ("GIT_DIR", "/first/.git"), ("TEMP", "/tmp")]);
        let sent = json!({ "CLAUDE_CODE_SESSION_ID": "second", "TEMP": null, "PATH": "/usr/bin" });
        let env = session_env(&machine, sent.as_object().unwrap());
        assert_eq!(env.get("CLAUDE_CODE_SESSION_ID"), Some("second"));
        assert_eq!((env.get("CLAUDE_KIT_LIVE"), env.get("GIT_DIR"), env.get("TEMP")), (None, None, None));
        assert_eq!(env.get("PATH"), Some("/usr/bin"));
    }
}
