//! One way's fixture: its folders, environment, the JavaScript run and the files a run left.

use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

use crate::Outcome;

/// The clock the hook tests pin, so a gate answers the same at any hour.
const PINNED_NOW: &str = "2026-06-15T12:00:00";
/// What a program needs to start, taken from the machine.
const INHERITED: &[&str] = &["PATH", "PATHEXT", "SystemRoot", "SystemDrive", "windir", "ComSpec"];
/// Each variable and the folder or file under the fixture it names.
const PLACES: &[(&str, &str)] = &[
    ("HOME", "home"),
    ("USERPROFILE", "home"),
    ("TEMP", "tmp"),
    ("TMP", "tmp"),
    ("TMPDIR", "tmp"),
    ("CLAUDE_HOME", "home/.claude"),
    ("CLAUDE_PLUGIN_ROOT", "plugin"),
    ("CLAUDE_KIT_TURN_STATE", "state"),
    ("CLAUDE_KIT_HOLDERS_DIR", "holders"),
    ("CLAUDE_KIT_REAP_STAMP_DIR", "reap"),
    ("CLAUDE_KIT_SEARCH_LOG_DIR", "search-log"),
    ("CLAUDE_KIT_CACHE_DIR", "cache"),
    ("CLAUDE_KIT_DB", "kit.sqlite"),
    ("CLAUDE_KIT_BUG_STORE", "store"),
    ("CLAUDE_KIT_REGISTRY", "registry.json"),
    ("CLAUDE_KIT_CONTEXT7_LEDGER", "home/.claude/context7-ledger.jsonl"),
];
const FOLDERS: &[&str] = &["home/.claude", "tmp", "plugin", "state", "holders", "reap", "repo/.ai", "store/.ai"];
const UNREAD: &[&str] = &[".git", "tmp"];

static NEXT: AtomicU32 = AtomicU32::new(0);

pub fn kit_root() -> String {
    jspath::normalize(Style::native(), &format!("{}/../../..", env!("CARGO_MANIFEST_DIR")))
}

/// The file of the JavaScript hook `name`: in `hooks/legacy`, or in `hooks` for one a kit script still runs.
pub fn js_hook(name: &str) -> String {
    let at = |folder: &str| jspath::normalize(Style::native(), &format!("{}/{folder}/{name}.mjs", kit_root()));
    let retired = at("hooks/legacy");
    if Path::new(&retired).exists() { retired } else { at("hooks") }
}

/// Makes a fixture folder nobody has used: a process id comes round again, and a folder its earlier holder could not
/// remove still holds that run's state.
fn unused_folder(way: &str) -> PathBuf {
    loop {
        let name = format!("kit-parity-{way}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let made = std::env::temp_dir().join(name);
        match fs::create_dir(&made) {
            Ok(()) => return made,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => panic!("fixture folder {}: {error}", made.display()),
        }
    }
}

pub struct Side {
    pub dir: String,
    pub repo: String,
    pub store: String,
    pub env: Env,
}

impl Side {
    /// Folders of the two ways have names of one length, so a file recording another's size records the same one.
    pub fn new(way: &str) -> Side {
        let made = unused_folder(way);
        let dir = jspath::realpath(made.to_str().expect("unicode temp path")).expect("real path");
        let at = |relative: &str| jspath::join(Style::native(), &[&dir, relative]);
        for folder in FOLDERS {
            fs::create_dir_all(at(folder)).expect("fixture folder");
        }
        fs::write(at("registry.json"), "{}\n").expect("registry");
        fs::write(at("store/.ai/config.yml"), "ids:\n  key: \"KIT\"\n").expect("store");

        let machine = Env::from_process();
        let mut env = Env::default();
        for name in INHERITED {
            if let Some(value) = machine.get(name) {
                env.set(name, value);
            }
        }
        for (name, place) in PLACES {
            env.set(name, &at(place));
        }
        env.set("CLAUDE_KIT_LIVE", "1");
        env.set("CLAUDE_KIT_NOW", PINNED_NOW);
        env.set("CLAUDE_KIT_WRITE_SETTLE_MS", "100");

        let side = Side { repo: at("repo"), store: at("store"), dir, env };
        side.git(&["init", "-q", "-b", "main"]);
        side
    }

    pub fn git(&self, args: &[&str]) {
        let done = Command::new("git").args(args).current_dir(&self.repo).env_clear().envs(self.env.iter()).status().expect("git");
        assert!(done.success(), "git {args:?}");
    }

    /// Writes a file under the fixture folder.
    pub fn write(&self, relative: &str, text: &str) {
        let file = jspath::join(Style::native(), &[&self.dir, relative]);
        fs::create_dir_all(jspath::dirname(Style::native(), &file)).expect("folder");
        fs::write(file, text).expect("write");
    }

    /// The hook as `hooks/legacy/hooks.json` ran it, from the working tree, in the fixture repo.
    pub fn run_js(&self, script: &str, payload: &Value) -> Outcome {
        let launcher = js_hook("compat-run");
        let mut child = Command::new("node")
            .args([&launcher, script])
            .current_dir(&self.repo)
            .env_clear()
            .envs(self.env.iter())
            .env("CLAUDE_KIT_PARITY_RUN", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("node");
        child.stdin.take().expect("stdin").write_all(payload.to_string().as_bytes()).expect("payload");
        let done = child.wait_with_output().expect("hook");
        Outcome {
            status: done.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
        }
    }

    /// Every file of the fixture by slashed path, git's own and the temp folder aside.
    pub(crate) fn files(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        read_into(Path::new(&self.dir), "", &mut found);
        found
    }
}

fn read_into(dir: &Path, relative: &str, found: &mut BTreeMap<String, String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if UNREAD.contains(&name.as_str()) {
            continue;
        }
        let child = if relative.is_empty() { name } else { format!("{relative}/{name}") };
        if entry.path().is_dir() {
            read_into(&entry.path(), &child, found);
        } else if let Ok(bytes) = fs::read(entry.path()) {
            found.insert(child, String::from_utf8_lossy(&bytes).into_owned());
        }
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
