//! SessionStart (hooks/review-lapse.mjs): review tickets that lapsed are closed and counted in one line. Which tickets
//! lapsed is judged here from the ticket files; only when one did is scripts/review-lapse.mjs started, which closes them
//! and rebuilds the views. Any failure says nothing.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_base::runner::{run_program, Program};
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::lapse_rule::{human_aliases, lapse_verdict};
use serde_json::Value;

pub const CHECK: &dyn Check = &ReviewLapse;

const SKIPPED: [&str; 2] = ["_TEMPLATE.md", "INDEX.md"];
const IN_REVIEW: &str = "review";

pub struct ReviewLapse;

impl Check for ReviewLapse {
    fn name(&self) -> &'static str {
        "review-lapse"
    }

    fn check_id(&self) -> &'static str {
        "lapse-sweep"
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = paths::git_root(call.work_dir(), &call.env);
        if !paths::adopted(&root) || !any_lapsed(call, &root) || call.time_is_up() {
            return Ok(Answer::pass());
        }
        let (count, warned) = sweep(call, &root);
        let answer = Answer::pass().note(&warned);
        Ok(match count {
            0 => answer,
            _ => answer.print(&format!("lapsed {count} review tickets (KIT-D107)\n")),
        })
    }
}

fn maintainers(call: &Call) -> HashSet<String> {
    let registry = read_registry(&registry_path(&call.env));
    let user = resolve_user(&call.env, registry.user.as_str());
    human_aliases(&user, &[])
}

/// True when the sweep would close a ticket. A ticket that cannot be read ends the sweep, as it does the script's.
fn any_lapsed(call: &Call, root: &str) -> bool {
    let folder = jspath::join(Style::native(), &[root, ".ai", "tickets"]);
    let Ok(entries) = fs::read_dir(&folder) else { return false };
    let humans = maintainers(call);
    let mut lapsed = false;
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".md") || SKIPPED.contains(&name.as_str()) {
            continue;
        }
        let path = entry.path();
        // The listing already holds the stamp, so an unchanged ticket outside review is not opened again.
        let stamp = entry.metadata().ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        if stamp.is_some_and(|stamp| not_in_review().get(&path) == Some(&stamp)) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { return false };
        let verdict = lapse_verdict(&String::from_utf8_lossy(&bytes), call.clock.now_ms, &humans);
        match stamp {
            Some(stamp) if verdict.status != IN_REVIEW => not_in_review().insert(path, stamp),
            _ => not_in_review().remove(&path),
        };
        lapsed |= verdict.eligible;
    }
    lapsed
}

/// The ticket files read as outside review, each with the time and size it had. No clock can lapse one of these.
fn not_in_review() -> MutexGuard<'static, HashMap<PathBuf, (SystemTime, u64)>> {
    static SEEN: LazyLock<Mutex<HashMap<PathBuf, (SystemTime, u64)>>> = LazyLock::new(Mutex::default);
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs the sweep and gives how many tickets it closed, with what it warned of.
fn sweep(call: &Call, root: &str) -> (usize, String) {
    let script = jspath::join(Style::native(), &[&call.kit_root, "scripts", "review-lapse.mjs"]);
    let ran = run_program(&Program {
        program: "node",
        args: &[&script, "--store", root, "--json"],
        cwd: call.work_dir(),
        env: &call.env,
        stdin: None,
        limit_ms: Some(u64::try_from(call.time_left().as_millis()).unwrap_or(u64::MAX)),
    });
    if !ran.succeeded() {
        return (0, String::new());
    }
    let result: Option<Value> = serde_json::from_slice(&ran.stdout).ok();
    let count = result.as_ref().and_then(|value| value.get("lapsed")?.as_array()).map_or(0, Vec::len);
    (count, String::from_utf8_lossy(&ran.stderr).into_owned())
}
