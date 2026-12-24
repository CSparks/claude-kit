//! The file that names the running service: `{ pid, port, token, root }` in a folder private to the user. Who can read it can
//! ask the service; a web page cannot.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::time::{Duration, SystemTime};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use crate::http;
use crate::proof::{self, NONCE_HEADER};

const DIR_ENV: &str = "CLAUDE_KIT_HOOK_SERVICE_DIR";
const DIR_NAME: &str = "claude-kit-hook-service";
const LEASE: &str = "service.json";
const STARTING: &str = "starting.lock";
const OFF: &str = "off";
/// A start that takes longer has died, and its lock is taken over.
const START_TIME: Duration = Duration::from_secs(20);
const HEALTH_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub pid: u32,
    pub port: u16,
    pub token: String,
    /// The kit folder it serves.
    pub root: String,
}

/// The folder of the lease and its locks.
#[derive(Clone, Debug)]
pub struct Place(String);

impl Place {
    pub fn of(env: &Env) -> Place {
        if let Some(dir) = env.non_empty(DIR_ENV) {
            return Place(dir.to_string());
        }
        let home = env.non_empty("CLAUDE_HOME").map_or_else(|| jspath::join(Style::native(), &[&env.home_dir(), ".claude"]), str::to_string);
        Place(jspath::join(Style::native(), &[&home, DIR_NAME]))
    }

    fn file(&self, name: &str) -> String {
        jspath::join(Style::native(), &[&self.0, name])
    }

    pub fn create(&self) -> io::Result<()> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&self.0)
    }

    /// The switch: while this file stands no service runs and every event goes to the JavaScript hooks.
    pub fn is_off(&self) -> bool {
        fs::exists(self.file(OFF)).unwrap_or(false)
    }

    /// The file of the hooks' times ([`crate::times`]).
    pub fn times(&self) -> String {
        self.file("times.jsonl")
    }

    pub fn read(&self) -> Option<Lease> {
        let value: Value = serde_json::from_slice(&fs::read(self.file(LEASE)).ok()?).ok()?;
        let text = |key: &str| value.get(key)?.as_str().map(str::to_string);
        Some(Lease {
            pid: u32::try_from(value.get("pid")?.as_u64()?).ok()?,
            port: u16::try_from(value.get("port")?.as_u64()?).ok()?,
            token: text("token")?,
            root: text("root")?,
        })
    }

    /// Replaces the lease in one step: no reader finds half of it.
    pub fn write(&self, lease: &Lease) -> io::Result<()> {
        let value = json!({ "pid": lease.pid, "port": lease.port, "token": lease.token, "root": lease.root });
        let temp = self.file(&format!("{LEASE}.{}.tmp", lease.pid));
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&temp)?.write_all(jstext::to_json(&value).as_bytes())?;
        fs::rename(&temp, self.file(LEASE))
    }

    pub fn remove_own(&self, lease: &Lease) {
        if self.read().as_ref() == Some(lease) {
            let _ = fs::remove_file(self.file(LEASE));
        }
    }

    /// The lease of a service that answers and proves itself. The port may be another program's by now: it gets no token.
    pub fn live(&self) -> Option<Lease> {
        let nonce = proof::random().ok()?;
        let answers = |lease: &Lease| {
            let (_, text) = http::send(lease.port, "GET", "/health", &[(NONCE_HEADER, &nonce)], "", HEALTH_WAIT).ok()?;
            Some(proof::open(&lease.token, &nonce, &text)?["pid"] == lease.pid)
        };
        self.read().filter(|lease| answers(lease) == Some(true))
    }

    /// Takes the right to start; one caller at a time holds it until the value is dropped.
    pub fn starting(&self) -> Option<Starting> {
        let file = self.file(STARTING);
        let take = || OpenOptions::new().write(true).create_new(true).open(&file);
        if take().is_ok() {
            return Some(Starting(file));
        }
        let held = fs::metadata(&file).and_then(|meta| meta.modified()).ok()?;
        if SystemTime::now().duration_since(held).is_ok_and(|age| age < START_TIME) {
            return None;
        }
        fs::remove_file(&file).ok()?;
        take().ok().map(|_| Starting(file.clone()))
    }
}

pub struct Starting(String);

impl Drop for Starting {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
