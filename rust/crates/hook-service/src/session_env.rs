//! The environment of the session an event came from. The service was started by some other session, so of its own environment
//! it uses only what every session of the machine shares. All else, a session's tokens first, comes with the request
//! (hooks/service-module/session-env.js) or is absent.

use kit_base::Env;
use serde_json::{Map, Value};

/// Set by the system or by the user's login. The last line stands for a request that leaves them out.
const MACHINE: &[&str] = &[
    "ALLUSERSPROFILE", "APPDATA", "COMMONPROGRAMFILES", "COMMONPROGRAMFILES(X86)", "COMMONPROGRAMW6432", "COMPUTERNAME", "COMSPEC",
    "DRIVERDATA", "HOMEDRIVE", "HOMEPATH", "LANG", "LOCALAPPDATA", "LOGNAME", "NUMBER_OF_PROCESSORS", "OS", "PATHEXT",
    "PROCESSOR_ARCHITECTURE", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432", "PUBLIC", "SHELL", "SYSTEMDRIVE",
    "SYSTEMROOT", "TZ", "USER", "USERNAME", "WINDIR",
    "PATH", "HOME", "USERPROFILE", "TEMP",
];
/// `LC_ALL` and its like.
const LOCALE: &str = "LC_";

pub fn is_machine(name: &str) -> bool {
    let name = name.to_uppercase();
    MACHINE.contains(&name.as_str()) || name.starts_with(LOCALE)
}

/// `machine` is the service's own environment; `sent` holds a text for a set name and null for one that is not set.
pub fn session_env(machine: &Env, sent: &Map<String, Value>) -> Env {
    let mut env = Env::empty(machine.is_windows());
    let shared = machine.iter().filter(|(name, _)| is_machine(name));
    for (name, value) in shared.chain(sent.iter().filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))) {
        env.set(name, value);
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nothing_of_the_starting_session_reaches_another() {
        let first = [("CLAUDE_CODE_SESSION_ID", "first"), ("CLAUDE_KIT_LIVE", "1"), ("GIT_DIR", "/first/.git"), ("GITHUB_TOKEN", "first"), ("MY_API_KEY", "first")];
        let machine = Env::from_pairs([("PATH", "/bin"), ("TEMP", "/tmp"), ("SystemRoot", "C:/Windows"), ("LC_ALL", "C")].into_iter().chain(first));
        let sent = json!({ "CLAUDE_CODE_SESSION_ID": "second", "TEMP": null, "PATH": "/usr/bin", "GIT_DIR": null });
        let env = session_env(&machine, sent.as_object().unwrap());
        let all: Vec<(&str, &str)> = env.iter().collect();
        assert!(all.iter().all(|(_, value)| *value != "first" && *value != "/first/.git") && env.get("CLAUDE_KIT_LIVE").is_none(), "{all:?}");
        assert_eq!((env.get("CLAUDE_CODE_SESSION_ID"), env.get("PATH")), (Some("second"), Some("/usr/bin")));
        assert_eq!((env.get("TEMP"), env.get("LC_ALL"), env.non_empty("SystemRoot").is_some()), (Some("/tmp"), Some("C"), true), "what the machine shares stays");
    }
}
