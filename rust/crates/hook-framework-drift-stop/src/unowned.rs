//! Framework files an agent left uncommitted when it was let go: it ended, or the main thread told it to hold or stop.
//! The next prompt names them and the agent, once per set of files (KIT-T2378).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use hook_core::Call;
use hook_reply_rules::stop::{field, session};
use hook_session_rules::framework_drift::discover::registered_checkouts_of;
use hook_session_rules::framework_drift::state::read_drift;
use hook_session_rules::Host;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::project_root;
use kit_store::frameworks::block_once::{already_sighted, first_sighting};
use kit_store::frameworks::frameworks::load_frameworks;
use kit_store::registry::{read_registry, registry_path};
use regex::Regex;
use serde_json::Value;

use crate::in_progress::{tail, Agents};
use crate::own_runs;
use crate::writes::{normal_path, session_writes, Writes, MAIN_THREAD};

/// How much of the main transcript's end is read for the messages that hold an agent.
const MESSAGES_READ: u64 = 1024 * 1024;
const ID_SHOWN: usize = 8;

/// A sentence of a message that orders its reader to hold or stop.
static HOLD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[.!;:\n])\s*(?:please\s+)?(?:hold|stop|pause|halt|stand down)\b|\bon hold\b").expect("a fixed pattern")
});

/// The agents, by id or name, whose latest message from the main thread holds them, and the tasks it stopped.
fn told_to_hold(transcript: &str) -> HashSet<String> {
    let mut held = HashSet::new();
    for row in tail(transcript, MESSAGES_READ).lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        if row["type"] != "assistant" {
            continue;
        }
        for block in row["message"]["content"].as_array().into_iter().flatten() {
            let input = &block["input"];
            match (block["name"].as_str(), input["to"].as_str().or_else(|| input["task_id"].as_str())) {
                (Some("SendMessage"), Some(to)) if !input["message"].as_str().is_some_and(|said| HOLD.is_match(said)) => {
                    held.remove(to);
                }
                (Some("SendMessage" | "TaskStop"), Some(to)) => {
                    held.insert(to.to_string());
                }
                _ => {}
            }
        }
    }
    held
}

fn agent_writes(written: &Writes) -> bool {
    written.values().any(|write| write.writers.iter().any(|writer| writer != MAIN_THREAD))
}

/// True when an agent of the session wrote a file, so the notice may ask git.
pub fn may_have_unowned(call: &Call) -> bool {
    let transcript = field(call, "transcript_path");
    is_local(transcript, Style::native()) && agent_writes(&session_writes(transcript))
}

/// The paths (normal form) of each set of let-go writers not looked at before, and what to record once git answered.
#[derive(Default)]
struct Fresh {
    paths: Vec<(String, String)>,
    seen: Vec<(String, String)>,
    /// By writers: the run of theirs that ended last.
    ran: BTreeMap<String, String>,
}

/// The registered framework checkouts a file was written under.
fn checkouts_written(call: &Call, written: &Writes) -> Vec<String> {
    let frameworks = load_frameworks(&jspath::join(Style::native(), &[&call.kit_root, "frameworks"]));
    let registry = read_registry(&registry_path(&call.env));
    registered_checkouts_of(&frameworks, &registry, written.keys()).into_iter().map(|checkout| checkout.path).collect()
}

/// `path`, in its normal form, lies in the checkout.
fn under(path: &str, checkout: &str) -> bool {
    path.strip_prefix(&normal_path(checkout)).is_some_and(|rest| rest.starts_with('/'))
}

/// Reads transcripts and records only, for files under `checkouts`: git is asked about nothing already looked at.
fn newly_let_go(call: &Call, transcript: &str, written: &Writes, checkouts: &[String]) -> Fresh {
    let project = project_root(field(call, "cwd"));
    let mut agents = Agents::new(transcript, &project, call.clock.now_ms).holding(told_to_hold(transcript));
    let mut by_writers: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    let mut fresh = Fresh::default();
    for (path, write) in written.iter().filter(|(path, _)| checkouts.iter().any(|checkout| under(path, checkout))) {
        if write.writers.contains(MAIN_THREAD) || write.writers.is_empty() || agents.holder(write, "", path).is_some() {
            continue;
        }
        let who: Vec<String> = write.writers.iter().map(|agent| agent.chars().take(ID_SHOWN).collect()).collect();
        let who = who.join(", ");
        if let Some(ran) = write.writers.iter().find_map(|agent| own_runs::last_ended(&project, agent, path)) {
            fresh.ran.insert(who.clone(), ran);
        }
        by_writers.entry(who).or_default().push(path);
    }
    for (who, mut paths) in by_writers {
        paths.sort_unstable();
        let listed: String = paths.iter().map(|path| format!("{path}\n")).collect();
        let scope: String = format!("unowned-{}-{who}", session(call)).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        if !already_sighted(&scope, &listed, &call.env) {
            fresh.paths.extend(paths.into_iter().map(|path| (path.clone(), who.clone())));
            fresh.seen.push((scope, listed));
        }
    }
    fresh
}

/// A line per agent and checkout for those of `fresh` that git holds as uncommitted, and whether every checkout was read
/// in time.
fn uncommitted_of(call: &Call, fresh: &Fresh, checkouts: &[String]) -> (Vec<String>, bool) {
    let host = Host { env: &call.env, kit_root: &call.kit_root };
    let mut lines = Vec::new();
    for checkout in checkouts.iter().filter(|checkout| fresh.paths.iter().any(|(path, _)| under(path, checkout))) {
        if call.time_is_up() {
            return (lines, false);
        }
        let drift = read_drift(checkout, host);
        let mut left: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for relative in drift.tracked_edits.iter().chain(&drift.untracked) {
            let file = normal_path(&jspath::join(Style::native(), &[checkout, relative]));
            if let Some((_, who)) = fresh.paths.iter().find(|(path, _)| *path == file) {
                left.entry(who).or_default().push(relative);
            }
        }
        let path = checkout.replace('\\', "/");
        lines.extend(left.into_iter().map(|(who, files)| {
            let ran = fresh.ran.get(who).map(|ran| format!(" ({ran})")).unwrap_or_default();
            format!("  agent {who}, {} file(s) in {path}: {}{ran}", files.len(), files.join(", "))
        }));
    }
    (lines, true)
}

/// The notice for the main thread, None when every uncommitted framework file has an owner or was already named.
pub fn unowned_notice(call: &Call) -> Option<String> {
    let transcript = field(call, "transcript_path");
    if !call.agent().is_empty() || !is_local(transcript, Style::native()) {
        return None;
    }
    let written = session_writes(transcript);
    if !agent_writes(&written) {
        return None;
    }
    let checkouts = checkouts_written(call, &written);
    let fresh = newly_let_go(call, transcript, &written, &checkouts);
    if fresh.paths.is_empty() {
        return None;
    }
    let (lines, all_read) = uncommitted_of(call, &fresh, &checkouts);
    if all_read {
        for (scope, listed) in &fresh.seen {
            first_sighting(scope, listed, &call.env);
        }
    }
    (!lines.is_empty()).then(|| {
        format!(
            "Framework files nobody holds (KIT-T2378): the agent that wrote them ended or was told to hold, and they are not committed.\n{}\nGive them to someone now: resume that agent to commit what compiles and passes, or dispatch another with these paths.",
            lines.join("\n")
        )
    })
}
