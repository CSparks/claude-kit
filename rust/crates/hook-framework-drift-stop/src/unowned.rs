//! Framework files an agent left uncommitted when it was let go: it ended, or the main thread told it to hold or stop.
//! The next prompt names them and the agent, once per set of files (KIT-T2378).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use hook_core::Call;
use hook_reply_rules::stop::{field, session};
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::project_root;
use kit_store::frameworks::block_once::first_sighting;
use regex::Regex;
use serde_json::Value;

use crate::in_progress::{tail, Agents};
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
    let mut agents = Agents::new(transcript, &project_root(field(call, "cwd")), call.clock.now_ms).holding(told_to_hold(transcript));
    let mut left: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for one in crate::unfinished(call, &written, &mut agents) {
        for relative in one.uncommitted {
            let file = normal_path(&jspath::join(Style::native(), &[&one.path, &relative]));
            let Some(write) = written.get(&file).filter(|write| !write.writers.contains(MAIN_THREAD)) else { continue };
            let who: Vec<String> = write.writers.iter().map(|agent| agent.chars().take(ID_SHOWN).collect()).collect();
            left.entry((who.join(", "), one.path.replace('\\', "/"))).or_default().push(relative);
        }
    }
    let lines: Vec<String> = left
        .into_iter()
        .filter_map(|((who, checkout), files)| {
            let scope: String = format!("unowned-{}-{who}-{checkout}", session(call)).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let named = files.join(", ");
            first_sighting(&scope, &named, &call.env).then(|| format!("  agent {who}, {} file(s) in {checkout}: {named}", files.len()))
        })
        .collect();
    (!lines.is_empty()).then(|| {
        format!(
            "Framework files nobody holds (KIT-T2378): the agent that wrote them ended or was told to hold, and they are not committed.\n{}\nGive them to someone now: resume that agent to commit what compiles and passes, or dispatch another with these paths.",
            lines.join("\n")
        )
    })
}
