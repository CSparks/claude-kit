//! SessionStart (hooks/review-lapse.mjs): review tickets that lapsed are closed and counted in one line. The database
//! names the tickets in review and only those files are read; only when one lapsed is scripts/review-lapse.mjs started,
//! which closes them and rebuilds the views. The start does not wait for it: the session's next event tells the count. Any
//! failure says nothing.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;

use hook_core::{Answer, Call, Check, Verdict};
use kit_background_facts::{Facts, Kind, Run, SHARED};
use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_base::runner::{run_program, Program};
use kit_store::cache::{project_items, say_once, Query, Unavailable};
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::lapse_rule::{human_aliases, lapse_verdict};
use serde_json::Value;

pub const CHECK: &dyn Check = &ReviewLapse { facts: &SHARED };

const SWEEP: Kind = Kind { name: "review-lapse", stale_after_ms: 60_000, limit_ms: 60_000 };

pub struct ReviewLapse {
    /// Where the sweep runs.
    pub facts: &'static Facts,
}

impl Check for ReviewLapse {
    fn name(&self) -> &'static str {
        "review-lapse"
    }

    fn check_id(&self) -> &'static str {
        "lapse-sweep"
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = paths::git_root(call.work_dir(), &call.env);
        if !paths::adopted(&root) {
            return Ok(Answer::pass());
        }
        match any_lapsed(call, &root) {
            Err(why) => {
                let session = call.payload.value().get("session_id").and_then(Value::as_str).unwrap_or("nosession");
                return Ok(Answer::pass().note(&say_once(&call.env, session, &why).unwrap_or_default()));
            }
            Ok(false) => return Ok(Answer::pass()),
            Ok(true) => {}
        }
        let script = jspath::join(Style::native(), &[&call.kit_root, "scripts", "review-lapse.mjs"]);
        let told = self.facts.tell(&SWEEP, [call.payload.session_id(), &root], &call.env, call.clock.now_ms, move |run| sweep(run, &script));
        Ok(told.iter().fold(Answer::pass(), |answer, line| answer.print(&format!("{line}\n"))))
    }
}

fn maintainers(call: &Call) -> HashSet<String> {
    let registry = read_registry(&registry_path(&call.env));
    let user = resolve_user(&call.env, registry.user.as_str());
    human_aliases(&user, &[])
}

/// True when the sweep would close a ticket. A ticket that cannot be read ends the sweep, as it does the script's.
fn any_lapsed(call: &Call, root: &str) -> Result<bool, Unavailable> {
    let query = Query { stores: &["tickets"], statuses: &["review"], ..Query::default() };
    let found = project_items(&call.env, root, query)?;
    let humans = maintainers(call);
    let mut lapsed = false;
    for (item, path) in found {
        if item.file.starts_with("tickets/archive/") {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            // Moved to the archive since the database was filled.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Ok(false),
        };
        lapsed |= lapse_verdict(&String::from_utf8_lossy(&bytes), call.clock.now_ms, &humans).eligible;
    }
    Ok(lapsed)
}

/// Runs the sweep and says how many tickets it closed.
fn sweep(run: &Run, script: &str) -> Option<String> {
    let args = [script, "--store", &run.repo, "--json"];
    let ran = run_program(&Program { program: "node", args: &args, cwd: &run.repo, env: &run.env, stdin: None, limit_ms: Some(run.left_ms()) });
    if !ran.succeeded() {
        return None;
    }
    let result: Option<Value> = serde_json::from_slice(&ran.stdout).ok();
    let count = result.as_ref().and_then(|value| value.get("lapsed")?.as_array()).map_or(0, Vec::len);
    Some(if count == 0 { String::new() } else { format!("lapsed {count} review tickets (KIT-D107)") })
}
