//! `claims --done <file> ...`: a writer lets go of its own claims on the files it is finished with. The hook
//! `hook-claims-release-gate` records who sent the plain call, so nobody lets go of another's.
//!
//! `claims --release <agent id> --reason "<why>"`: the main thread lets go of everything a dead agent holds. It runs only on
//! the one-use stamp that hook exports to a main thread's call, and only when the agent wrote nothing for [`QUIET_MIN`]
//! minutes. The release is a `killed` row of the project's agent list. An agent without claims whose row is still open has
//! that row ended the same way.

use std::path::Path;

use hook_claims_release_gate::done_call::take;
use hook_claims_release_gate::stamp::{consume_stamp, STAMP_ENV};
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::paths::{git_root, git_root_of_file};
use kit_broker::flags::Flags;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::command::{Answer, Call, MISUSED};
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::subagent_transcript::{claude_home, last_activity_ms};
use kit_store::tickets::agent_roster::{ending_row, record_agent, updated_row, Row};
use kit_store::tickets::model_tag::Definitions;
use serde_json::{json, Value};

use crate::{refused, said};

/// The minutes without a write after which an agent may be called dead.
pub const QUIET_MIN: i64 = 5;
const MS_PER_MINUTE: f64 = 60_000.0;
const QUIET_MS: f64 = QUIET_MIN as f64 * MS_PER_MINUTE;
const REFUSED: i32 = MISUSED;
const USAGE_CODE: i32 = 64;
const USAGE: &str = "usage: claims --done <file> ...   (your own files)\n       claims --release <agent id> --reason \"<why>\"   (main thread only)";

fn holders(call: &Call) -> Holders {
    Holders { dir: holders_dir(&call.env) }
}

fn row(fields: Value) -> Row {
    fields.as_object().cloned().unwrap_or_default()
}

struct Release<'a> {
    call: &'a Call,
    id: &'a str,
    reason: &'a str,
    /// The project whose agent list tells of the release.
    root: String,
}

impl Release<'_> {
    fn has_store(&self) -> bool {
        Path::new(&jspath::join(Style::native(), &[&self.root, ".ai"])).exists()
    }

    fn minutes_since(&self, at: f64) -> i64 {
        ((self.call.now_ms as f64 - at) / MS_PER_MINUTE).round() as i64
    }

    fn is_quiet(&self, last: f64) -> bool {
        self.call.now_ms as f64 - last >= QUIET_MS
    }

    fn record(&self, row: &Row) {
        let Call { env, kit_root, now_ms, .. } = self.call;
        let ladder = read_ladder(&Definitions { env, kit_root }).ok();
        record_agent(&self.root, row, *now_ms, ladder.as_ref(), env);
    }

    /// Ends the open row of an agent that holds nothing.
    fn end_row(&self) -> Answer {
        let nothing = format!("claims --release: no claim or hold is recorded for {}; nothing to release", self.id);
        if !self.has_store() {
            return said(&nothing);
        }
        if let Some(last) = last_activity_ms(&json!({ "id": self.id }), &claude_home(&self.call.env)).filter(|last| !self.is_quiet(*last)) {
            let (id, minutes) = (self.id, self.minutes_since(last));
            return refused(REFUSED, &format!("claims --release: agent {id} wrote its transcript {minutes} min ago (ending its row needs {QUIET_MIN} quiet minutes): it is alive, or it has not been dead long enough"));
        }
        let summary = format!("roster row ended by the main thread: {}", self.reason);
        let patch = row(json!({ "status": "killed", "reason": "released", "summary": summary, "source": "claims-release" }));
        let Some(ending) = ending_row(&self.root, &Value::from(self.id), &patch) else { return said(&nothing) };
        self.record(&ending);
        said(&format!("{nothing}; its in-flight roster row is ended (killed)"))
    }

    fn answer(&self) -> Answer {
        let held = holders(self.call);
        let entries = held.agent_entries(self.id);
        let mut agents: Vec<&str> = Vec::new();
        for entry in &entries {
            if !agents.contains(&entry.agent.as_str()) {
                agents.push(&entry.agent);
            }
        }
        let agent = match agents[..] {
            [] => return self.end_row(),
            [agent] => agent,
            _ => {
                let (id, count, names) = (self.id, agents.len(), agents.join(", "));
                return refused(REFUSED, &format!("claims --release: {id} names {count} agents ({names}); give the full id"));
            }
        };
        let last = entries.iter().map(|entry| entry.beat_at).max().unwrap_or(0) as f64;
        let minutes = self.minutes_since(last);
        if !self.is_quiet(last) {
            return refused(REFUSED, &format!("claims --release: agent {agent} wrote {minutes} min ago (a release needs {QUIET_MIN} quiet minutes): it is alive, or it has not been dead long enough"));
        }
        held.release_agent(agent);
        if self.has_store() {
            let summary = format!("claims released by the main thread: {}", self.reason);
            self.record(&updated_row(&Value::from(agent), &row(json!({ "status": "killed", "summary": summary }))));
        }
        said(&format!("claims --release: released {} claim(s) and hold(s) of agent {agent} (last write {minutes} min ago); recorded in the roster", entries.len()))
    }
}

fn release(call: &Call, id: &str, reason: &str) -> Answer {
    let reason = trim(reason);
    if id.is_empty() || reason.is_empty() {
        return refused(USAGE_CODE, "claims --release <agent id> --reason \"<why>\": both are required");
    }
    if !consume_stamp(call.env.get(STAMP_ENV).unwrap_or_default(), id, &call.env, call.now_ms) {
        return refused(REFUSED, "claims --release: refused. It runs only from a main-thread call the kit stamped (hooks/claims-release-gate.mjs); a subagent raises it to the main thread, and a stamp is single-use and lasts 60 seconds");
    }
    let root = Some(git_root(&call.cwd, &call.env)).filter(|root| !root.is_empty()).unwrap_or_else(|| call.cwd.clone());
    Release { call, id, reason, root }.answer()
}

fn done(call: &Call, files: &[String]) -> Answer {
    if files.is_empty() {
        return refused(USAGE_CODE, "claims --done <file> [<file> ...]: name the files you are finished with");
    }
    let Some(writer) = take(files, &call.cwd, &call.env, call.now_ms) else {
        return refused(REFUSED, "claims --done: refused, the kit could not tell who calls. Send it again, alone on the line: claims --done <file>");
    };
    let held = holders(call);
    let lines = files.iter().map(|file| {
        let path = call.resolve(file);
        let rel = repo_relative(&path, &call.env);
        if held.release_claim(&git_root_of_file(&path, &call.env), &writer.session, &writer.agent, &rel) {
            format!("claims --done: released {rel}; other writers may edit it now. Uncommitted lines of yours stay in the tree and go with whoever commits it next.")
        } else {
            format!("claims --done: you hold no claim on {rel}; nothing to release")
        }
    });
    said(&lines.collect::<Vec<_>>().join("\n"))
}

pub fn run(call: &Call) -> Option<Answer> {
    let flags = Flags::of(&call.args);
    if let Some(id) = flags.value("release") {
        return Some(release(call, id, flags.value("reason").unwrap_or_default()));
    }
    let Some(at) = call.args.iter().position(|word| word == "--done") else { return Some(refused(USAGE_CODE, USAGE)) };
    let files: Vec<String> = call.args[at + 1..].iter().filter(|word| !word.starts_with("--")).cloned().collect();
    Some(done(call, &files))
}
