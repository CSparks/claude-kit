//! The lines of the build shims, answered at once and carried out one after another by one thread of the resident service. A line
//! that comes while one like it still waits is the same sweep: every sweep measures every folder on record.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

use kit_base::quiet_work::step_back;
use kit_broker::builds::receipt::sweep_home;
use kit_store::command::{Answer, Call};
use kit_store::registry::registry_path;

use crate::command::{built_folder, is_unattended, record_build, run};

struct Waiting {
    calls: Vec<Call>,
    /// The thread that carries them out is there.
    is_served: bool,
}

static WAITING: Mutex<Waiting> = Mutex::new(Waiting { calls: Vec::new(), is_served: false });

fn waiting() -> std::sync::MutexGuard<'static, Waiting> {
    WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What a sweep is about: the machine's records and its projects.
fn matter(call: &Call) -> (String, String) {
    (sweep_home(&call.env), registry_path(&call.env))
}

fn serve() {
    step_back();
    loop {
        let next = {
            let mut waiting = waiting();
            if waiting.calls.is_empty() {
                waiting.is_served = false;
                return;
            }
            waiting.calls.remove(0)
        };
        // A sweep that breaks off gives its locks back as it unwinds, and the next one is not stopped by it.
        let _ = panic::catch_unwind(AssertUnwindSafe(|| run(&next)));
    }
}

/// Takes a line of a shim's; `None` for any other line, which needs a program of its own.
pub fn take(call: &Call) -> Option<Answer> {
    if !is_unattended(&call.args) {
        return None;
    }
    // On record before the answer, so a sweep that is waiting measures this folder too.
    let is_wanted = built_folder(&call.args).is_none_or(|target| record_build(call, target));
    if is_wanted {
        let mut waiting = waiting();
        if !waiting.calls.iter().any(|known| matter(known) == matter(call)) {
            waiting.calls.push(call.clone());
        }
        if !waiting.is_served {
            waiting.is_served = std::thread::Builder::new().name("build-sweep".to_string()).spawn(serve).is_ok();
        }
    }
    Some(Answer::default())
}
