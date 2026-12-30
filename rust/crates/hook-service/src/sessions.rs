//! The environment of each session, kept at its start for the events that come by `http`: such an event says which session it is
//! of and nothing of its environment. Only names the hooks, git and cargo read are kept, and nothing secret, as it lies on disk.

use std::fs;
use std::io;
use std::time::{Duration, SystemTime};

use kit_base::Env;
use serde_json::{Map, Value};

use crate::files::{read_object, replace};
use crate::lease::{Place, DIR_ENV};
use crate::session_env::session_env;

const SESSION_ID: &str = "CLAUDE_CODE_SESSION_ID";
const NAMES: &[&str] = &["PATH", "HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR", "CDPATH", "PLUGIN_ROOT", "GNUPGHOME", "SSL_CERT_FILE", "NO_PROXY"];
const PREFIXES: &[&str] = &["CLAUDE_", "KIT_", "BROKER_", "RG_", "CODEX_", "GIT_", "GH_", "SSH_", "CARGO_", "RUSTUP_", "XDG_", "NODE_"];
const SECRET: &[&str] = &["TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "_KEY"];
/// A session that went on this long without a new start keeps no more than the machine's own environment.
const KEPT_FOR: Duration = Duration::from_secs(60 * 24 * 60 * 60);

fn is_kept(name: &str) -> bool {
    let name = name.to_uppercase();
    let is_known = NAMES.contains(&name.as_str()) || PREFIXES.iter().any(|prefix| name.starts_with(prefix));
    is_known && !SECRET.iter().any(|word| name.contains(word))
}

/// The file of a session; `None` for an id that is no plain word.
fn file_of(place: &Place, session: &str) -> Option<String> {
    let is_plain = !session.is_empty() && session.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    is_plain.then(|| format!("{}/{session}.json", place.sessions()))
}

fn sweep(place: &Place) {
    for entry in fs::read_dir(place.sessions()).into_iter().flatten().flatten() {
        let made = entry.metadata().and_then(|meta| meta.modified()).ok();
        if made.and_then(|made| SystemTime::now().duration_since(made).ok()).is_some_and(|age| age > KEPT_FOR) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn keep(place: &Place, session: &str, env: &Env) -> io::Result<()> {
    let file = file_of(place, session).ok_or_else(|| io::Error::other("the event names no session"))?;
    place.create()?;
    fs::create_dir_all(place.sessions())?;
    sweep(place);
    let kept: Map<String, Value> = env.iter().filter(|(name, _)| is_kept(name)).map(|(name, value)| (name.to_string(), value.into())).collect();
    replace(&file, &kept.into())
}

/// The environment of an event of `session`. One that kept none, as it began before the door did, has the machine's own.
pub fn env_of(place: &Place, machine: &Env, session: &str) -> Env {
    let kept = file_of(place, session).and_then(|file| read_object(&file)).and_then(|kept| kept.as_object().cloned()).unwrap_or_default();
    let mut env = session_env(machine, &kept);
    env.set(SESSION_ID, session);
    env.set(DIR_ENV, place.dir());
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn a_session_gets_its_own_environment_back_and_no_secret_reaches_the_disk() {
        let dir = TempDir::new("sessions");
        let place = Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]));
        let own = Env::from_pairs([("CLAUDE_KIT_DB", "mine.sqlite"), ("GIT_AUTHOR_NAME", "Ann"), ("PATH", "/own"), ("GH_TOKEN", "hidden"), ("CLAUDE_API_KEY", "hidden"), ("OTHER", "x")]);
        keep(&place, "one-1", &own).unwrap();
        let machine = Env::from_pairs([("PATH", "/machine"), ("CLAUDE_KIT_DB", "of the starter")]);
        let env = env_of(&place, &machine, "one-1");
        assert_eq!([env.get("CLAUDE_KIT_DB"), env.get("GIT_AUTHOR_NAME"), env.get("PATH"), env.get(SESSION_ID)], [Some("mine.sqlite"), Some("Ann"), Some("/own"), Some("one-1")]);
        let written = fs::read_to_string(dir.path("service/sessions/one-1.json")).unwrap();
        assert!(!written.contains("hidden") && !written.contains("OTHER"), "{written}");
        let other = env_of(&place, &machine, "two-2");
        assert_eq!((other.get("PATH"), other.get("CLAUDE_KIT_DB"), other.get(DIR_ENV)), (Some("/machine"), None, Some(place.dir())));
    }

    #[test]
    fn a_session_id_is_no_path() {
        let dir = TempDir::new("sessions");
        let place = Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]));
        for id in ["", "../service", "a/b", "c:x"] {
            assert!(keep(&place, id, &Env::from_pairs([("PATH", "/own")])).is_err(), "{id}");
        }
    }
}
