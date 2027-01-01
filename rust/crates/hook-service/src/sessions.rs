//! The environment of each session, kept from its start to its end for the events that come by `http`: such an event says which
//! session it is of and nothing of its environment. It lies on disk, so it holds the variables named here and no other.

use std::fs;
use std::io;
use std::time::{Duration, SystemTime};

use kit_base::Env;
use serde_json::{Map, Value};

use crate::files::{read_object, replace};
use crate::lease::{Place, DIR_ENV};
use crate::session_env::session_env;

const SESSION_ID: &str = "CLAUDE_CODE_SESSION_ID";
/// Each variable the hooks read, or git, ssh and cargo need for the session. None of them holds a secret: a token
/// (`GH_TOKEN`) or an address that may hold a password (`HTTPS_PROXY`) does not reach the disk, and no hook gets it.
const NAMES: &[&str] = &[
    "PATH", "HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR", "CDPATH", "PLUGIN_ROOT", "BASH_ENV",
    "CLAUDE_AGENT", "CLAUDE_CODE_SUBAGENT_MODEL", "CLAUDE_CODE_TMPDIR", "CLAUDE_CONFIG_DIR", "CLAUDE_HOME", "CLAUDE_PLUGIN_ROOT", "CLAUDE_PROJECT_DIR",
    "CLAUDE_KIT_ALLOW_FABLE", "CLAUDE_KIT_ALLOW_LICENSE", "CLAUDE_KIT_ALLOW_LIVE_TREE", "CLAUDE_KIT_ALLOW_STASH", "CLAUDE_KIT_BROKER_GATE",
    "CLAUDE_KIT_BUDGET_STAMP", "CLAUDE_KIT_BUG_STORE", "CLAUDE_KIT_BUILD_BUDGET_FILE", "CLAUDE_KIT_BUILD_SLOT_DIR", "CLAUDE_KIT_BUILD_WRITER",
    "CLAUDE_KIT_CACHE_DIR", "CLAUDE_KIT_CLAIMS_STAMP", "CLAUDE_KIT_CONTEXT7_LEDGER", "CLAUDE_KIT_DATA_SYNC_HOME", "CLAUDE_KIT_DB",
    "CLAUDE_KIT_DECK_HOME", "CLAUDE_KIT_DIFFICULTY_SINCE", "CLAUDE_KIT_EDIT_WAIT_S", "CLAUDE_KIT_GATE_DRY_RUN", "CLAUDE_KIT_HOLDERS_DIR",
    "CLAUDE_KIT_HOOK_LIMIT_MS", "CLAUDE_KIT_LADDER_ROOT", "CLAUDE_KIT_LIVE", "CLAUDE_KIT_LIVE_TREE_MINUTES", "CLAUDE_KIT_NOW",
    "CLAUDE_KIT_OWN_OWNERS", "CLAUDE_KIT_PHYSICAL_CORES", "CLAUDE_KIT_PIN_FETCH", "CLAUDE_KIT_PRIVATE", "CLAUDE_KIT_Q_LOCK_TIMEOUT_MS", "CLAUDE_KIT_REAP_STAMP_DIR",
    "CLAUDE_KIT_REGISTRY", "CLAUDE_KIT_REPO", "CLAUDE_KIT_RULES_APART", "CLAUDE_KIT_RUNTIME", "CLAUDE_KIT_SEARCH_LOG_DIR", "CLAUDE_KIT_STEAMDECK",
    "CLAUDE_KIT_SWEEP_HOME", "CLAUDE_KIT_SWEEP_SCHEDULED", "CLAUDE_KIT_SYNC_WORKER", "CLAUDE_KIT_TASKS_BASE", "CLAUDE_KIT_TRANSCRIPTS_BASE",
    "CLAUDE_KIT_TURN_STATE", "CLAUDE_KIT_UNBOUNDED_AI", "CLAUDE_KIT_WRITE_SETTLE_MS",
    "CODEX_HOME", "KIT_AGENT", "KIT_USER","BROKER_LEGACY_DEFAULTS", "RG_UNATTENDED",
    "GIT_ASKPASS", "GIT_AUTHOR_DATE", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_NAME", "GIT_CEILING_DIRECTORIES", "GIT_COMMITTER_DATE",
    "GIT_COMMITTER_EMAIL", "GIT_COMMITTER_NAME", "GIT_COMMON_DIR", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_NOSYSTEM", "GIT_CONFIG_SYSTEM", "GIT_DIR",
    "GIT_INDEX_FILE", "GIT_SSH", "GIT_SSH_COMMAND", "GIT_WORK_TREE", "GH_CONFIG_DIR", "GH_HOST", "GH_REPO", "SSH_AGENT_PID", "SSH_ASKPASS",
    "SSH_AUTH_SOCK", "GNUPGHOME", "CARGO_HOME", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
    "NODE_EXTRA_CA_CERTS", "NODE_OPTIONS",
    "SSL_CERT_FILE", "NO_PROXY", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR",
];
/// A session that was killed leaves its file, and one that went on this long without a new start has the machine's own
/// environment.
const KEPT_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);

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
    let kept: Map<String, Value> = NAMES.iter().filter_map(|name| Some((name.to_string(), env.get(name)?.into()))).collect();
    replace(&file, &kept.into())
}

/// The session has ended.
pub fn forget(place: &Place, session: &str) {
    if let Some(file) = file_of(place, session) {
        let _ = fs::remove_file(file);
    }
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
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;
    use crate::session_env::is_machine;
    use hook_core::testing::TempDir;

    fn place(dir: &TempDir) -> Place {
        Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]))
    }

    #[test]
    fn a_session_gets_its_own_environment_back_and_only_named_variables_reach_the_disk() {
        let dir = TempDir::new("sessions");
        let place = place(&dir);
        let hidden = [("GH_TOKEN", "hidden"), ("CLAUDE_API_KEY", "hidden"), ("CLAUDE_KIT_NEW_SETTING", "hidden"), ("GIT_PASSPHRASE", "hidden"), ("HTTPS_PROXY", "hidden")];
        let own = Env::from_pairs([("CLAUDE_KIT_DB", "mine.sqlite"), ("GIT_AUTHOR_NAME", "Ann"), ("PATH", "/own")].into_iter().chain(hidden));
        keep(&place, "one-1", &own).unwrap();
        let machine = Env::from_pairs([("PATH", "/machine"), ("CLAUDE_KIT_DB", "of the starter")]);
        let env = env_of(&place, &machine, "one-1");
        assert_eq!([env.get("CLAUDE_KIT_DB"), env.get("GIT_AUTHOR_NAME"), env.get("PATH"), env.get(SESSION_ID)], [Some("mine.sqlite"), Some("Ann"), Some("/own"), Some("one-1")]);
        let written = fs::read_to_string(dir.path("service/sessions/one-1.json")).unwrap();
        assert!(!written.contains("hidden"), "{written}");
        let other = env_of(&place, &machine, "two-2");
        assert_eq!((other.get("PATH"), other.get("CLAUDE_KIT_DB"), other.get(DIR_ENV)), (Some("/machine"), None, Some(place.dir())));
        forget(&place, "one-1");
        assert!(!Path::new(&dir.path("service/sessions/one-1.json")).exists());
    }

    #[test]
    fn a_session_id_is_no_path() {
        let dir = TempDir::new("sessions");
        let place = place(&dir);
        dir.write("service/lease.json", "{}");
        for id in ["", "../service", "../lease", "a/b", "c:x"] {
            assert!(keep(&place, id, &Env::from_pairs([("PATH", "/own")])).is_err(), "{id}");
            forget(&place, id);
        }
        assert!(Path::new(&dir.path("service/lease.json")).exists());
    }

    const FAMILIES: &[&str] = &["ANTHROPIC_", "BROKER_", "CARGO_", "CLAUDE_", "CODEX_", "GH_", "GITHUB_", "GIT_", "KIT_", "NODE_", "PLUGIN_", "RG_", "RUSTUP_", "XDG_"];
    /// Not a session's: settings of the service, of Codex's program and of the build runner, a name the compiler reads, and
    /// names the code only sets, takes away or matches.
    const NOT_KEPT: &[&str] = &[
        "CLAUDE_KIT_RUN_CANCEL_FILE", "CLAUDE_KIT_UNDER_TEST", "KIT_SERVER_PORT", "CLAUDE_KIT_BUILD_WIDTH", "CLAUDE_KIT_COMMIT_FREE_BYTES", "CLAUDE_KIT_GAME_RUNNING", DIR_ENV, "CLAUDE_KIT_CODEX_LIMIT_MS", "CLAUDE_KIT_INDEXER",
        "CARGO_MANIFEST_DIR", "NODE_PATH", "GIT_CONFIG_COUNT", "GIT_OPTIONAL_LOCKS", "GIT_TERMINAL_PROMPT", "GIT_EDITOR", "GIT_SEQUENCE_EDITOR",
        "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_NAMESPACE", "GIT_PREFIX", "GH_TOKEN", "GITHUB_TOKEN", SESSION_ID,
    ];
    const NOT_KEPT_FAMILIES: &[&str] = &["KIT_HOOKS_", "KIT_T", "KIT_STOP_", "KIT_COMPARE_"];

    fn sources(dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            if path.is_dir() && name != "tests" {
                sources(&path, found);
            } else if name.ends_with(".rs") && !name.starts_with("test") && !name.ends_with("_tests.rs") {
                found.push(fs::read_to_string(path).unwrap().split("#[cfg(test)]").next().unwrap().to_string());
            }
        }
    }

    /// Programs with an environment of their own, the web page, which has the service's, and commands, whose request carries
    /// every variable of the caller.
    const NO_HOOKS: &[&str] = &["hook-parity", "kit-build", "kit-builds", "kit-cap", "kit-q", "kit-records", "kit-sweep", "kit-t", "kit-web"];

    #[test]
    fn every_variable_the_hooks_read_is_named() {
        let mut all = Vec::new();
        for entry in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).unwrap().flatten() {
            if !NO_HOOKS.contains(&entry.file_name().to_string_lossy().as_ref()) {
                sources(&entry.path().join("src"), &mut all);
            }
        }
        let is_name = |text: &str| text.len() > 1 && !text.ends_with('_') && text.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
        let mut read = BTreeSet::new();
        for source in &all {
            let pieces: Vec<&str> = source.split('"').collect();
            for pair in pieces.windows(2) {
                let is_read = pair[0].ends_with("env.get(") || pair[0].ends_with("env.non_empty(") || FAMILIES.iter().any(|family| pair[1].starts_with(family));
                if is_read && is_name(pair[1]) {
                    read.insert(pair[1]);
                }
            }
        }
        let is_known = |name: &&&str| NAMES.contains(*name) || NOT_KEPT.contains(*name) || is_machine(name) || NOT_KEPT_FAMILIES.iter().any(|family| name.starts_with(family));
        let missing: Vec<_> = read.iter().filter(|name| !is_known(name)).collect();
        assert!(read.len() > 50 && missing.is_empty(), "{} read, of which no session keeps {missing:?}", read.len());
    }
}
