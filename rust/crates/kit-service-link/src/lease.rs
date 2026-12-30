//! The file that names the running service: `{ pid, port, token, root, notice? }` in a folder private to the user. Who can read
//! it can ask the service; a web page cannot. The client tells each session a `notice` once. A damaged file in this folder
//! counts as missing ([`crate::files`]).

use std::fs::{self, OpenOptions};
use std::io;
use std::time::{Duration, SystemTime};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{json, Value};

use crate::files::{read_object, replace, set_aside, Kind};
use crate::http;
use crate::proof::{self, NONCE_HEADER};

pub const DIR_ENV: &str = "CLAUDE_KIT_HOOK_SERVICE_DIR";
const DIR_NAME: &str = "claude-kit-hook-service";
/// The folder of a working checkout's service lies in the shared one and is named so.
const CHECKOUT: &str = "checkout-";
const LEASE: &str = "service.json";
const STARTING: &str = "starting.lock";
const OFF: &str = "off";
const REFUSED: &str = "refused.json";
/// The kit copy that passed its self-check last.
const PROVED: &str = "proved.json";
/// The file by which one event of the whole machine starts the service.
const CLAIM: &str = "start.claim";
const TIMES: &str = "times.jsonl";
const FALLBACKS: &str = "fallbacks.jsonl";
const PAUSES: &str = "pauses.jsonl";
const STARTS: &str = "starts";
const LOADED: &str = "loaded";
const SESSIONS: &str = "sessions";
const DOOR: &str = "door.json";
const FILES: [&str; 9] = [LEASE, STARTING, CLAIM, REFUSED, PROVED, TIMES, FALLBACKS, PAUSES, DOOR];
const CALLERS: &str = "callers";
const FOLDERS: [&str; 4] = [STARTS, LOADED, SESSIONS, CALLERS];
/// A start that takes longer has died, and its lock is taken over.
const START_TIME: Duration = Duration::from_secs(60);
/// A dead service is seen at once, as its port takes no connection. This long one waits for a slow one.
const HEALTH_WAIT: Duration = Duration::from_secs(20);
/// A copy that did not take over is not tried again before this.
const REFUSED_FOR: Duration = Duration::from_secs(60 * 60);

const SERVING: u16 = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub pid: u32,
    pub port: u16,
    pub token: String,
    /// The kit folder it serves.
    pub root: String,
}

impl Lease {
    /// The status its service gives its health with, None when what answers does not prove itself. The port may be another
    /// program's by now: it gets no token.
    fn health(&self, wait: Duration) -> Option<u16> {
        let nonce = proof::random().ok()?;
        let (status, text) = http::send(self.port, "GET", "/health", &[(NONCE_HEADER, &nonce)], "", wait).ok()?;
        (proof::open(&self.token, &nonce, &text)?["pid"] == self.pid).then_some(status)
    }

    /// True when its service proves itself and takes events.
    pub fn answers(&self) -> bool {
        self.answers_within(HEALTH_WAIT)
    }

    /// [`Lease::answers`] for a caller that has another way and does not wait long.
    pub fn answers_within(&self, wait: Duration) -> bool {
        self.health(wait) == Some(SERVING)
    }

    /// True when its service proves itself, one that is leaving too.
    pub fn is_proved(&self) -> bool {
        self.health(HEALTH_WAIT).is_some()
    }
}

fn lease_of(value: &Value) -> Option<Lease> {
    let text = |key: &str| value.get(key)?.as_str().map(str::to_string);
    Some(Lease {
        pid: u32::try_from(value.get("pid")?.as_u64()?).ok()?,
        port: u16::try_from(value.get("port")?.as_u64()?).ok()?,
        token: text("token")?,
        root: text("root")?,
    })
}

fn json_of(lease: &Lease) -> Value {
    json!({ "pid": lease.pid, "port": lease.port, "token": lease.token, "root": lease.root })
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// The folder of the lease and its locks.
#[derive(Clone, Debug)]
pub struct Place(String);

impl Place {
    /// The folder of the service a session asks. One that runs a working checkout (`CLAUDE_KIT_LIVE=1`) has its own: neither
    /// serves the other's sessions. `root` stands for the plugin's folder where the session names none.
    pub fn of_session(env: &Env, root: &str) -> Place {
        let shared = Place::of(env);
        if env.get("CLAUDE_KIT_LIVE") != Some("1") {
            return shared;
        }
        let plugin = env.non_empty("CLAUDE_PLUGIN_ROOT").unwrap_or(root);
        let words: Vec<&str> = plugin.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        let name = words.iter().enumerate().filter(|(at, word)| !word.is_empty() || *at == 0 || at + 1 == words.len());
        Place(shared.file(&format!("{CHECKOUT}{}", name.map(|(_, word)| *word).collect::<Vec<_>>().join("-"))))
    }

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

    /// Makes the folder. Gives the new names of what stood in the place of its files and was moved out of the way.
    pub fn create(&self) -> io::Result<Vec<String>> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&self.0)?;
        let belongs = FILES.map(|name| (name, Kind::File)).into_iter().chain(FOLDERS.map(|name| (name, Kind::Folder)));
        Ok(belongs.filter_map(|(name, kind)| set_aside(&self.file(name), kind)).collect())
    }

    /// The switch: while this file stands no service runs and a program of its own answers each event ([`crate::once`]). The
    /// one in the shared folder holds for a checkout's service too.
    pub fn is_off(&self) -> bool {
        let is_checkout = jspath::basename(Style::native(), &self.0).starts_with(CHECKOUT);
        let shared = is_checkout.then(|| jspath::join(Style::native(), &[&self.0, "..", OFF]));
        [Some(self.file(OFF)), shared].into_iter().flatten().any(|file| fs::exists(file).unwrap_or(false))
    }

    /// The events a program of its own answered, one line each.
    pub fn fallbacks(&self) -> String {
        self.file(FALLBACKS)
    }

    /// The pauses of the checks, one line each ([`crate::pause`]).
    pub fn pauses(&self) -> String {
        self.file(PAUSES)
    }

    /// The starts of the last minute and hour ([`crate::starts`]).
    pub fn starts(&self) -> String {
        self.file(STARTS)
    }

    /// A folder of the process's own for [`crate::self_check`].
    pub fn check_dir(&self) -> String {
        self.file(&format!("check-{}", std::process::id()))
    }

    /// The folder the service's files are in.
    pub fn dir(&self) -> &str {
        &self.0
    }

    /// The file of the hooks' times ([`crate::times`]).
    pub fn times(&self) -> String {
        self.file(TIMES)
    }

    pub fn read(&self) -> Option<Lease> {
        lease_of(&read_object(&self.file(LEASE))?)
    }

    /// The folder of the sessions' environments ([`crate::sessions`]).
    pub fn sessions(&self) -> String {
        self.file(SESSIONS)
    }

    /// The folder of the signs that a session's module loaded ([`crate::loaded`]).
    pub fn loaded(&self) -> String {
        self.file(LOADED)
    }

    /// The folder of the programs that may send the door events ([`crate::door::peer`]).
    pub fn callers(&self) -> String {
        self.file(CALLERS)
    }

    /// The lease of the door ([`crate::door`]). One that died leaves its lease, one that ended does not.
    pub fn door(&self) -> Option<Lease> {
        lease_of(&read_object(&self.file(DOOR))?)
    }

    pub fn write_door(&self, lease: &Lease) -> io::Result<()> {
        replace(&self.file(DOOR), &json_of(lease))
    }

    pub fn remove_door(&self, lease: &Lease) {
        if self.door().as_ref() == Some(lease) {
            let _ = fs::remove_file(self.file(DOOR));
        }
    }

    /// Takes the lease from the one that has it, which goes on for `linger`. While another copy stands refused, the lease tells
    /// every session so.
    pub fn write(&self, lease: &Lease, linger: Duration) -> io::Result<()> {
        let notice = self.refusal().filter(|(root, _)| *root != lease.root).map(|(root, why)| notice_of(&root, &why, lease));
        let mut earlier = self.unended();
        if let Some(last) = self.read().filter(|last| last.token != lease.token) {
            let mut last = json_of(&last);
            last["until"] = Value::from(now_ms().saturating_add(linger.as_millis() as u64));
            earlier.push(last);
        }
        self.write_with(lease, &notice.unwrap_or_default(), earlier)?;
        let _ = fs::remove_file(self.file(CLAIM));
        Ok(())
    }

    fn write_with(&self, lease: &Lease, notice: &str, earlier: Vec<Value>) -> io::Result<()> {
        let mut value = json_of(lease);
        if !notice.is_empty() {
            value["notice"] = Value::from(notice);
        }
        if !earlier.is_empty() {
            value["earlier"] = Value::from(earlier);
        }
        replace(&self.file(LEASE), &value)
    }

    fn unended(&self) -> Vec<Value> {
        let kept = read_object(&self.file(LEASE)).and_then(|lease| lease["earlier"].as_array().cloned()).unwrap_or_default();
        kept.into_iter().filter(|lease| lease["until"].as_u64().is_some_and(|until| until > now_ms())).collect()
    }

    /// The services that had the lease before and still end the calls that began with them, the last one first.
    pub fn earlier(&self) -> Vec<Lease> {
        self.unended().iter().rev().filter_map(lease_of).collect()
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
            let _ = self.write_with(&lease, &notice_of(root, why, &lease), self.unended());
        }
    }

    pub fn record_refusal(&self, root: &str, why: &str) {
        let _ = replace(&self.file(REFUSED), &json!({ "root": root, "why": why }));
    }

    pub fn forget_refusal(&self) {
        let _ = fs::remove_file(self.file(REFUSED));
    }

    /// The copy refused within the last hour, and why.
    fn refusal(&self) -> Option<(String, String)> {
        let file = self.file(REFUSED);
        let since = fs::metadata(&file).and_then(|meta| meta.modified()).ok()?;
        if SystemTime::now().duration_since(since).is_ok_and(|age| age >= REFUSED_FOR) {
            return None;
        }
        let value = read_object(&file)?;
        Some((value["root"].as_str()?.to_string(), value["why"].as_str().unwrap_or("").to_string()))
    }

    /// Why the service of `root` did not take over, while that is no reason to try it again.
    pub fn refused(&self, root: &str) -> Option<String> {
        self.refusal().filter(|(refused, _)| refused == root).map(|(_, why)| why)
    }

    /// Keeps that `program` of the kit folder `root` passed its self-check.
    pub fn record_proof(&self, root: &str, program: &str) {
        let _ = replace(&self.file(PROVED), &json!({ "root": root, "program": program, "build": build_of(program) }));
    }

    /// The kit folder and the program that passed the self-check last, while that program is still the same file.
    pub fn proved(&self) -> Option<(String, String)> {
        let value = read_object(&self.file(PROVED))?;
        let (root, program, build) = (value["root"].as_str()?, value["program"].as_str()?, value["build"].as_str()?);
        (build_of(program)? == build).then(|| (root.to_string(), program.to_string()))
    }

    /// The lease of a service that answers and proves itself.
    pub fn live(&self) -> Option<Lease> {
        self.read().filter(Lease::answers)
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

    /// What the running service has to say of itself.
    pub fn notice(&self) -> Option<String> {
        read_object(&self.file(LEASE))?["notice"].as_str().map(str::to_string)
    }

    /// Takes the start of the service in hand for the whole machine; the service removes the claim once it serves. The error is
    /// how long another one has held it; a claim that can be neither made nor removed is held for ever.
    pub fn claim_start(&self) -> Result<(), Duration> {
        let _ = self.create();
        let file = self.file(CLAIM);
        let take = || OpenOptions::new().write(true).create_new(true).open(&file).map(drop);
        let Err(error) = take() else { return Ok(()) };
        let Some(made) = fs::metadata(&file).and_then(|meta| meta.modified()).ok() else {
            return Err(if error.kind() == io::ErrorKind::AlreadyExists { Duration::ZERO } else { Duration::MAX });
        };
        let age = SystemTime::now().duration_since(made).unwrap_or_else(|ahead| ahead.duration());
        if age < START_TIME {
            return Err(age);
        }
        fs::remove_file(&file).and_then(|()| take()).map_err(|_| Duration::MAX)
    }

    pub fn leave_start(&self) {
        let _ = fs::remove_file(self.file(CLAIM));
    }
}

/// What tells a program from one built later under the same name.
fn build_of(program: &str) -> Option<String> {
    let meta = fs::metadata(program).ok()?;
    let made = meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", meta.len(), made.as_millis()))
}

fn notice_of(refused: &str, why: &str, serving: &Lease) -> String {
    let name = |root: &str| jspath::basename(Style::native(), root).to_string();
    format!(
        "hook service: the kit copy {} did not take over: {why}. The service of {} goes on answering, and that copy is not tried again for an hour. After a fix: npm run service:restart in the kit's checkout.",
        name(refused),
        name(&serving.root)
    )
}

pub struct Starting(String);

impl Drop for Starting {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
