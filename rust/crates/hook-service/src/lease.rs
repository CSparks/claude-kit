//! The file that names the running service: `{ pid, port, token, root, notice? }` in a folder private to the user. Who can read
//! it can ask the service; a web page cannot. The client tells each session a `notice` once.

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
const REFUSED: &str = "refused.json";
/// The file by which one event of the whole machine starts the service (hooks/service-module/client.js).
const CLAIM: &str = "start.claim";
/// A start that takes longer has died, and its lock is taken over.
const START_TIME: Duration = Duration::from_secs(60);
/// A dead service is seen at once, as its port takes no connection. This long one waits for a slow one.
const HEALTH_WAIT: Duration = Duration::from_secs(20);
/// A copy that did not take over is not tried again before this.
const REFUSED_FOR: Duration = Duration::from_secs(60 * 60);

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

    /// The switch: while this file stands no service runs and a program of its own answers each event ([`crate::once`]).
    pub fn is_off(&self) -> bool {
        fs::exists(self.file(OFF)).unwrap_or(false)
    }

    /// The events a program of its own answered, one line each.
    pub fn fallbacks(&self) -> String {
        self.file("fallbacks.jsonl")
    }

    /// The starts of the last minute and hour ([`crate::starts`]).
    pub fn starts(&self) -> String {
        self.file("starts")
    }

    /// A folder of the process's own for [`crate::self_check`].
    pub fn check_dir(&self) -> String {
        self.file(&format!("check-{}", std::process::id()))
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
        self.write_with(lease, "")?;
        let _ = fs::remove_file(self.file(CLAIM));
        Ok(())
    }

    fn write_with(&self, lease: &Lease, notice: &str) -> io::Result<()> {
        let mut value = json!({ "pid": lease.pid, "port": lease.port, "token": lease.token, "root": lease.root });
        if !notice.is_empty() {
            value["notice"] = Value::from(notice);
        }
        let temp = self.file(&format!("{LEASE}.{}.tmp", std::process::id()));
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

    /// Keeps why the service of `root` did not take over, and has the lease tell every session of the one that goes on.
    pub fn refuse(&self, root: &str, why: &str) {
        self.record_refusal(root, why);
        if let Some(lease) = self.read() {
            let name = |root: &str| jspath::basename(Style::native(), root).to_string();
            let notice = format!(
                "hook service: the kit copy {} did not take over: {why}. The service of {} goes on answering, and that copy is not tried again for an hour. After a fix: npm run service:restart in the kit's checkout.",
                name(root),
                name(&lease.root)
            );
            let _ = self.write_with(&lease, &notice);
        }
    }

    pub fn record_refusal(&self, root: &str, why: &str) {
        let _ = fs::write(self.file(REFUSED), jstext::to_json(&json!({ "root": root, "why": why })));
    }

    pub fn forget_refusal(&self) {
        let _ = fs::remove_file(self.file(REFUSED));
    }

    /// Why the service of `root` did not take over, while that is no reason to try it again.
    pub fn refused(&self, root: &str) -> Option<String> {
        let file = self.file(REFUSED);
        let since = fs::metadata(&file).and_then(|meta| meta.modified()).ok()?;
        if SystemTime::now().duration_since(since).is_ok_and(|age| age >= REFUSED_FOR) {
            return None;
        }
        let value: Value = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
        (value.get("root")?.as_str()? == root).then(|| value["why"].as_str().unwrap_or("").to_string())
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
