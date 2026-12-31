//! The shell calls of every session that can write, from their start until no call they overlapped can still run.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::{adopted, git_root};
use kit_base::Env;
use kit_store::registry::registry_path;

use crate::commits::log_length;
use crate::compare::Changes;
use crate::gitlinks::{gitlinks, Gitlink};
use crate::leads::{kind_of, Kind, Place};
use crate::tree::{self, Tree};

/// The longest a foreground shell call runs, and a minute more.
pub(crate) const LONGEST_CALL_MS: i64 = 11 * 60 * 1000;
/// A call that ended this long ago overlapped none that still runs.
const KEPT_MS: i64 = 2 * LONGEST_CALL_MS;
const REGISTRY_NAME: &str = "claude-kit-projects";

static CALLS: Mutex<Vec<Arc<Running>>> = Mutex::new(Vec::new());

/// What stood before the call.
#[derive(Debug, Default)]
pub(crate) struct Baseline {
    /// `None` when only the time of a change tells: a build, or a repo without `.ai` that the call may adopt.
    pub files: Option<Arc<Tree>>,
    /// Listed only for a call that names the store.
    pub store: Option<Arc<Tree>>,
    pub links: Vec<Gitlink>,
    /// Read only for a call that names it; the inner `None` is a file that was not there.
    pub registry: Option<Option<Vec<u8>>>,
}

#[derive(Debug)]
pub(crate) struct Running {
    session: String,
    /// "" for the main thread.
    agent: String,
    id: String,
    /// "" outside a repo.
    pub root: String,
    pub dir: String,
    pub kind: Kind,
    pub command: String,
    /// The earliest it can have begun, when it is lost.
    pub start_ms: i64,
    /// Nothing was noted before it.
    pub lost: bool,
    /// It goes on after its Post.
    background: bool,
    end_ms: OnceLock<i64>,
    /// When its agent's next call began: its end if it was interrupted, which no event tells. A call sent in one message
    /// with the next still runs then, and its own end counts once it is known.
    next_ms: OnceLock<i64>,
    registry: String,
    /// How long HEAD's log was before the call.
    pub log_length: OnceLock<u64>,
    baseline: OnceLock<Mutex<Baseline>>,
    /// The call began before its listing was done, so the listing can hold what the call wrote.
    listed_late: AtomicBool,
    changes: OnceLock<Result<Arc<Changes>, String>>,
    left_unjudged: AtomicBool,
    judged: AtomicBool,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Running {
    fn is(&self, call: &Call) -> bool {
        self.id == call.payload.tool_use_id() && self.session == call.payload.session_id()
    }

    pub fn names_registry(&self) -> bool {
        self.kind == Kind::Unlisted && self.command.contains(REGISTRY_NAME)
    }

    pub fn names_store(&self) -> bool {
        self.kind == Kind::Unlisted && (self.command.contains(".ai") || self.dir.contains(".ai"))
    }

    pub fn registry_now(&self) -> Option<Vec<u8>> {
        std::fs::read(&self.registry).ok()
    }

    /// Lists what stands before the call; the second hook to ask waits for the first.
    pub fn list(&self, env: &Env) {
        self.baseline.get_or_init(|| {
            if self.kind == Kind::Unlisted {
                self.log_length.get_or_init(|| log_length(&self.root));
            }
            let mut before = Baseline::default();
            if self.names_registry() {
                before.registry = Some(self.registry_now());
            }
            if self.kind > Kind::Builder && !self.root.is_empty() {
                before.links = gitlinks(&self.root, env);
            }
            if self.kind > Kind::Builder && adopted(&self.root) {
                before.files = Some(tree::files(&self.root, env));
                before.store = self.names_store().then(|| tree::store_files(&self.root, env));
            }
            Mutex::new(before)
        });
    }

    fn ran_between(&self, from_ms: i64, to_ms: i64) -> bool {
        self.start_ms <= to_ms && self.end_ms.get().or_else(|| self.next_ms.get()).is_none_or(|&end| self.background || end > from_ms)
    }

    pub fn changes(&self, call: &Call) -> Result<Arc<Changes>, String> {
        let compared = self.changes.get_or_init(|| {
            let held = self.baseline.get().filter(|_| !self.listed_late.load(Ordering::SeqCst));
            let before = held.map(|held| std::mem::take(&mut *lock(held))).unwrap_or_default();
            Changes::of(self, &before, call).map(Arc::new)
        });
        compared.clone()
    }

    pub fn list_is_late(&self) {
        self.listed_late.store(true, Ordering::SeqCst);
    }

    /// `leave` notes that nobody judged the call, `lift` takes the note back. They may run beside each other in any
    /// order, and a judged call ends without the note: each side says what it did before it looks at the other.
    pub fn leave_unjudged(&self, leave: impl FnOnce(), lift: impl FnOnce()) {
        self.left_unjudged.store(true, Ordering::SeqCst);
        leave();
        if self.judged.load(Ordering::SeqCst) {
            lift();
        }
    }

    pub fn judge(&self, lift: impl FnOnce()) {
        self.judged.store(true, Ordering::SeqCst);
        if self.left_unjudged.load(Ordering::SeqCst) {
            lift();
        }
    }
}

pub(crate) fn in_powershell(call: &Call) -> bool {
    call.payload.tool_name().eq_ignore_ascii_case("powershell")
}

/// The record of the call, made on the first ask. `None` for a call that has nothing to compare. One that is `lost` ran
/// already, and nobody noted when it began.
pub(crate) fn begin(call: &Call, lost: bool) -> Option<Arc<Running>> {
    if call.payload.session_id().is_empty() {
        return None;
    }
    let command = call.payload.command();
    let home = call.env.home_dir();
    let (kind, _) = kind_of(command, in_powershell(call), Place { dir: call.work_dir(), kit_root: &call.kit_root, home: &home });
    if kind == Kind::Reader {
        return None;
    }
    // A network or device path is never opened.
    let dir = if is_local(call.work_dir(), Style::native()) { call.work_dir() } else { "" };
    let new = Running {
        session: call.payload.session_id().to_string(),
        agent: call.agent(),
        id: call.payload.tool_use_id().to_string(),
        root: if dir.is_empty() { String::new() } else { git_root(dir, &call.env) },
        dir: jspath::slashed(dir),
        kind,
        command: command.to_string(),
        start_ms: call.clock.now_ms - if lost { LONGEST_CALL_MS } else { 0 },
        lost,
        background: call.payload.tool_input().get("run_in_background").is_some_and(|flag| flag == true),
        end_ms: OnceLock::new(),
        next_ms: OnceLock::new(),
        registry: registry_path(&call.env),
        log_length: OnceLock::new(),
        baseline: OnceLock::new(),
        listed_late: AtomicBool::new(false),
        changes: OnceLock::new(),
        left_unjudged: AtomicBool::new(false),
        judged: AtomicBool::new(false),
    };
    if new.root.is_empty() && !new.names_registry() {
        return None;
    }
    let mut calls = lock(&CALLS);
    calls.retain(|running| call.clock.now_ms - running.start_ms < KEPT_MS);
    if let Some(first) = calls.iter().find(|running| running.is(call)) {
        return Some(Arc::clone(first));
    }
    for earlier in calls.iter().filter(|running| !running.background && running.session == new.session && running.agent == new.agent) {
        earlier.next_ms.get_or_init(|| new.start_ms);
    }
    calls.push(Arc::new(new));
    calls.last().cloned()
}

pub(crate) fn known(call: &Call) -> Option<Arc<Running>> {
    lock(&CALLS).iter().find(|running| running.is(call)).cloned()
}

pub(crate) fn end(call: &Call) -> Option<Arc<Running>> {
    let found = known(call)?;
    found.end_ms.get_or_init(|| call.clock.now_ms);
    Some(found)
}

pub(crate) fn forget(call: &Call) {
    lock(&CALLS).retain(|running| !running.is(call));
}

/// The other calls of the same repo that ran at some time from `from_ms` to `to_ms`.
pub(crate) fn others_between(this: &Running, from_ms: i64, to_ms: i64) -> Vec<Arc<Running>> {
    let calls = lock(&CALLS);
    let others = calls.iter().filter(|other| !(other.id == this.id && other.session == this.session) && other.root == this.root && other.ran_between(from_ms, to_ms));
    others.cloned().collect()
}
