//! `agent-registry-stale` (hooks/dispatch-agent-loaded.mjs): a kit agent added after the session started is not known to
//! the Agent tool. A warning.
//!
//! A definition file not modified since the session started was there at the start. For one that changed later, the day
//! it was added comes from the list the publish writes; git is asked only in a kit that carries no list.

use std::fs;
use std::io::Read;
use std::time::UNIX_EPOCH;

use kit_base::clock::Clock;
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::local_date::local_date;
use kit_base::local_files;
use kit_store::tickets::dispatch_ladder::ladder_root;
use kit_store::tickets::js_text::date_parse;
use serde_json::Value;

use crate::facts::Facts;
use crate::text::pattern;

pub(crate) const AGENT_LOADED_CHECK: &str = "agent-registry-stale";
const HEAD_BYTES: u64 = 64 * 1024;
/// Agent name to the seconds its definition was first committed (scripts/publish-agent-dates.mjs).
const ADDED_LIST: &str = "agents-added.json";
const MS_PER_SECOND: i64 = 1000;

fn millis(time: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    time.ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as i64)
}

/// The first timestamp of the transcript, else the time its file was made.
fn session_start_ms(transcript: &str) -> Option<i64> {
    let file = local_files::open(transcript).ok()?;
    let made = millis(file.metadata().ok()?.created());
    let mut head = Vec::new();
    file.take(HEAD_BYTES).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    pattern!(r#""timestamp":"([^"]+)""#).captures(&head).and_then(|found| date_parse(&found[1])).or(made)
}

/// The UTC date `toISOString` prints.
fn day(ms: i64) -> String {
    local_date(Clock::fixed(ms, 0))
}

/// When the agent's definition was first committed: from the list a published kit carries, else from the checkout's log.
fn added_ms(facts: &Facts, kit: &str, agent: &str, relative: &str) -> Option<i64> {
    let seconds = match fs::read_to_string(jspath::join(Style::native(), &[kit, ADDED_LIST])) {
        Ok(listed) => serde_json::from_str::<Value>(&listed).ok()?.get(agent)?.as_i64()?,
        Err(_) => {
            let log = git(&["log", "--diff-filter=A", "--format=%ct", "--", relative], kit, &facts.call.env);
            jstext::trim(&log).split('\n').rfind(|line| !line.is_empty())?.parse().ok()?
        }
    };
    Some(seconds * MS_PER_SECOND)
}

pub(crate) fn unloaded_agent_warning(facts: &Facts) -> Option<String> {
    let field = |key: &str| facts.input.get(key).and_then(Value::as_str).filter(|t| !t.is_empty());
    let kind = field("subagent_type").or_else(|| field("agent_type"))?;
    let agent = pattern!(r"^[A-Za-z0-9_-]+:([A-Za-z0-9_-]+)$").captures(kind)?.get(1)?.as_str();
    let kit = ladder_root(&facts.call.env, &facts.call.kit_root);
    let relative = format!("agents/{agent}.md");
    let changed = millis(fs::metadata(jspath::join(Style::native(), &[kit, &relative])).ok()?.modified())?;
    let started = session_start_ms(facts.call.payload.text("transcript_path"))?;
    if changed <= started {
        return None;
    }
    let added = added_ms(facts, kit, agent, &relative)?;
    if added <= started {
        return None;
    }
    Some(
        [
            format!("WARNING: agent type \"{kind}\" was added to the kit ({}) after this session started ({}) (KIT-T431).", day(added), day(started)),
            "A session loads plugin agents once at start, so the Agent tool will likely answer \"not found\".".to_string(),
            format!("Fix: run /reload-plugins, or restart the session. Until then dispatch general-purpose with agents/{agent}.md as the brief."),
        ]
        .join("\n"),
    )
}
