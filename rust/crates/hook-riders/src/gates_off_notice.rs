//! PostToolUse, UserPromptSubmit, SessionStart: tells a session that runs hooks where others run none (KIT-T2412,
//! KIT-T2414, KIT-T2455). Two findings, said once a day on the machine, the first to the maintainer too:
//!
//! - a live Claude Code process that was prompted and has sent the hook service no event (it loaded the kit while the
//!   hooks were off, or their module did not load);
//! - hooks of the kit that Codex's `config.toml` holds switched off.
//!
//! Each run, those before a tool call too, marks its own session as served. A process is judged only for a prompt after the first run on the machine.

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hook_core::{Answer, Call, Check, Event, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::{excluded_trees, Env};
use kit_broker::lock::pid_alive;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::registry::{read_registry, registry_path};
use serde_json::{json, Value};

/// A prompt this young may still be on its way to the service.
const GRACE_MS: i64 = 120_000;
/// Under Claude's home, which every session of the user shares, whatever its temp folder.
const SERVED_DIR: &str = "claude-kit-served";
/// A mark is dropped after this long; a session still running makes it again at its next event.
const MARK_KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const TOLD_AGAIN_MS: i64 = 24 * 60 * 60 * 1000;
/// One record for all sessions: a new session does not say again what another said today (KIT-D247).
const SAID_ON_THIS_MACHINE: &str = "gates-off";
const WATCH_STAMP: &str = "watch-since";
const CODEX_HOOK_KEY: &str = "[hooks.state.\"claude-kit@";

pub struct GatesOffNotice;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The folder a variable names, else the one of this name in the home folder.
fn home_of(env: &Env, variable: &str, name: &str) -> String {
    env.non_empty(variable).map_or_else(|| join(&[&env.home_dir(), name]), str::to_string)
}

/// A session id is a file name here, so one that is a path names no session.
fn is_id(session: &str) -> bool {
    !session.is_empty() && session.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Marks `session` as heard from now (kit-q's `unserved` takes an old mark for none) and gives the time of the first mark on
/// this machine.
fn mark_served(dir: &str, session: &str, now_ms: i64) -> Option<i64> {
    fs::create_dir_all(dir).ok()?;
    let stamp = join(&[dir, WATCH_STAMP]);
    let since = fs::read_to_string(&stamp).ok().and_then(|text| text.trim().parse().ok());
    if since.is_none() {
        fs::write(&stamp, now_ms.to_string()).ok()?;
    }
    if is_id(session) {
        let mark = join(&[dir, session]);
        let at = UNIX_EPOCH + Duration::from_millis(u64::try_from(now_ms).ok()?);
        if !Path::new(&mark).exists() {
            drop_old_marks(dir, at);
        }
        File::options().write(true).create(true).truncate(false).open(mark).and_then(|open| open.set_modified(at)).ok()?;
    }
    Some(since.unwrap_or(now_ms))
}

fn drop_old_marks(dir: &str, now: SystemTime) {
    let is_old = |entry: &fs::DirEntry| {
        let written = entry.metadata().and_then(|data| data.modified());
        entry.file_name() != WATCH_STAMP && written.is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > MARK_KEPT))
    };
    for entry in fs::read_dir(dir).into_iter().flatten().flatten().filter(is_old) {
        // A mark that stays costs one empty file.
        let _ = fs::remove_file(entry.path());
    }
}

/// `"<name>" (<folder>)` of each window.
fn windows(silent: &[Value]) -> String {
    let text = |record: &Value, key: &str| record[key].as_str().unwrap_or("").to_string();
    silent.iter().map(|record| format!("\"{}\" ({})", text(record, "name"), text(record, "cwd"))).collect::<Vec<_>>().join(", ")
}

fn agent_text(silent: &[Value]) -> String {
    format!(
        "The kit's checks run in THIS session. They do not run in these other windows, which never sent the hook service an event: {}. Only a restart there loads them: exit, then `claude --resume`. The maintainer is shown this too: do not repeat it, and do not stop those programs yourself.",
        windows(silent)
    )
}

/// What the maintainer is shown, who may never see what the agent was told.
fn user_text(silent: &[Value]) -> String {
    format!(
        "Kit checks are ON in this session. They are off in other windows that are still open: {}. To switch them on there: exit that window, then run `claude --resume`.",
        windows(silent)
    )
}

/// The record of each live, prompted, interactive Claude Code process the service never heard from.
fn ungated(call: &Call, dir: &str, since: i64) -> Vec<Value> {
    let env = &call.env;
    let records = join(&[&home_of(env, "CLAUDE_HOME", ".claude"), "sessions"]);
    let Ok(entries) = fs::read_dir(records) else { return Vec::new() };
    let excluded = read_registry(&registry_path(env)).excluded;
    let roots = excluded_trees::excluded_roots(&json!({ "excluded": excluded }));
    let mut found: Vec<Value> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| serde_json::from_str::<Value>(&fs::read_to_string(entry.path()).ok()?).ok())
        .filter(|record| {
            let session = record["sessionId"].as_str().unwrap_or("");
            let prompted = record["promptedAt"].as_i64().unwrap_or(0);
            record["kind"] == "interactive"
                && prompted > since
                && call.clock.now_ms - prompted >= GRACE_MS
                && is_id(session)
                && !Path::new(&join(&[dir, session])).exists()
                && record["pid"].as_i64().is_some_and(pid_alive)
                && excluded_trees::excluded_root(record["cwd"].as_str().unwrap_or(""), &roots, &call.cwd).is_none()
        })
        .collect();
    found.sort_by_key(|record| record["pid"].as_i64());
    found
}

/// The events of the kit's hooks that Codex's configuration holds switched off.
fn switched_off(config: &str) -> Vec<&str> {
    let mut event = None;
    let mut off = Vec::new();
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            // `…:hooks/codex/hooks.json:<event>:<group>:<hook>"]`
            event = line.starts_with(CODEX_HOOK_KEY).then(|| line.rsplit(':').nth(2)).flatten();
        } else if line.split_once('=').is_some_and(|(key, value)| key.trim() == "enabled" && value.trim() == "false") {
            off.extend(event);
        }
    }
    off
}

fn codex_off(env: &Env) -> Option<String> {
    let config = fs::read_to_string(join(&[&home_of(env, "CODEX_HOME", ".codex"), "config.toml"])).ok()?;
    let off = switched_off(&config);
    (!off.is_empty()).then(|| {
        format!(
            "Codex, not this session: its config.toml holds these kit hooks switched off: {}. Codex runs none of them: no standing rules, no record of a ruling, no check of a tool call, as each name covers. Tell the maintainer: `/hooks` in Codex switches them on. Do not edit the file yourself.",
            off.join(", ")
        )
    })
}

impl Check for GatesOffNotice {
    fn name(&self) -> &'static str {
        "gates-off-notice"
    }

    fn check_id(&self) -> &'static str {
        "gates-off"
    }

    fn run(&self, call: &Call) -> Verdict {
        let session = call.payload.session_id();
        let dir = join(&[&home_of(&call.env, "CLAUDE_HOME", ".claude"), SERVED_DIR]);
        let since = mark_served(&dir, session, call.clock.now_ms);
        // Before a call only the mark is made. A subagent's text would not reach the maintainer's session.
        if call.event() == Event::PreToolUse || !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let silent = since.map(|since| ungated(call, &dir, since)).unwrap_or_default();
        let others = (!silent.is_empty()).then(|| agent_text(&silent));
        let text = others.into_iter().chain(codex_off(&call.env)).collect::<Vec<_>>().join("\n");
        let finding = format!("{text}\n{}", call.clock.now_ms / TOLD_AGAIN_MS);
        if text.is_empty() || !first_sighting(SAID_ON_THIS_MACHINE, &finding, &call.env) {
            return Ok(Answer::pass());
        }
        let answer = Answer::pass().context(text);
        Ok(if silent.is_empty() { answer } else { answer.tell_user(user_text(&silent)) })
    }
}
