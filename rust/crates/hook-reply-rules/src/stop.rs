//! What every Stop hook takes from its call: the payload's fields, the transcript digest and the closing reply.

use std::sync::Arc;

use hook_core::Call;
use kit_base::jspath::Style;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jstext;
use kit_base::kit_command::second_reading;
use kit_base::local_path::is_local;
use kit_base::Env;
use kit_store::cache::{is_indexed, Unavailable};
use kit_store::dispatch::turn_text::{calls_of, turn_of, TurnCall, TurnText};
use kit_store::exclusions::marker_excluded_lines;
use kit_store::tickets::id_utils::read_id_config;
use kit_store::transcript::{shared, Digest};
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::Value;

/// The turn state of the call's user, where the JavaScript hooks keep it too.
pub fn turn_store(call: &Call) -> TurnStore {
    #[cfg(unix)]
    let uid = std::fs::metadata(call.env.home_dir()).ok().map(|home| std::os::unix::fs::MetadataExt::uid(&home));
    #[cfg(not(unix))]
    let uid = None;
    TurnStore { dir: state_dir(&call.env, uid), uid, dry_run: is_gate_dry_run(&call.env) }
}

/// A database read of the project at `root`, taken as empty when the database answers and holds no file of the
/// project: it holds none until the project has an item. Only a database that cannot answer stays an error.
pub fn or_empty<T: Default>(env: &Env, root: &str, found: Result<T, Unavailable>) -> Result<T, Unavailable> {
    found.or_else(|why| {
        let scope = read_id_config(&std::path::Path::new(root).join(".ai")).key;
        if is_indexed(env, &scope) == Ok(false) {
            Ok(T::default())
        } else {
            Err(why)
        }
    })
}

/// JavaScript truthiness of a payload field.
pub fn set(call: &Call, key: &str) -> bool {
    match call.payload.value().get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn field<'a>(call: &'a Call, key: &str) -> &'a str {
    call.payload.value().get(key).and_then(Value::as_str).unwrap_or("")
}

/// `p.session_id || 'nosession'`.
pub fn session(call: &Call) -> &str {
    Some(field(call, "session_id")).filter(|s| !s.is_empty()).unwrap_or("nosession")
}

/// The digest of the payload's `transcript_path`, read once for all hooks of the event. `None` when the payload names
/// none or it cannot be read.
pub fn digest(call: &Call) -> Option<Arc<Digest>> {
    let path = field(call, "transcript_path");
    (!path.is_empty() && is_local(path, Style::native())).then(|| shared(&call.env, path)).flatten()
}

/// The current turn's calls of the tools named; none when there is no transcript.
pub fn calls(call: &Call, tools: &[&str]) -> Vec<TurnCall> {
    digest(call).map(|digest| calls_of(&digest, tools)).unwrap_or_default()
}

/// True when the turn made a call of one of these tools that was not refused.
pub fn reached(call: &Call, tools: &[&str]) -> bool {
    calls(call, tools).iter().any(|c| !c.denied)
}

/// The command of each shell call of the turn, and its second reading where it has one: what a check looks for something to
/// refuse in, never for what excuses the turn.
pub fn shell_commands(call: &Call) -> Vec<String> {
    let commands = calls(call, &["Bash", "PowerShell"]).into_iter();
    let sent = commands.filter_map(|c| c.input.get("command").and_then(Value::as_str).map(str::to_string));
    sent.flat_map(|command| {
        let second = second_reading(&command).map(|reading| reading.text);
        [Some(command), second].into_iter().flatten()
    })
    .collect()
}

/// The guard most Stop hooks open with: a repeated stop or an event with no transcript named, a subagent, a repo that
/// has not adopted the kit or excludes this check.
pub fn main_thread_stop(call: &Call, check_id: &str) -> bool {
    !set(call, "stop_hook_active") && set(call, "transcript_path") && call.agent().is_empty() && call.adopted() && !call.excluded(check_id, ".")
}

/// The current turn of the payload's transcript.
pub fn turn(call: &Call) -> Option<TurnText> {
    digest(call).and_then(|digest| turn_of(&digest, None, false))
}

/// The reply the payload carries, else the newest text block of the turn: the transcript is read only without one.
pub fn closing_text(call: &Call) -> String {
    let carried = field(call, "last_assistant_message");
    if !jstext::trim(carried).is_empty() {
        return carried.to_string();
    }
    let newest = turn(call).and_then(|turn| turn.blocks.into_iter().rev().find(|b| b.kind == "text"));
    newest.map(|b| b.text).unwrap_or_default()
}

/// The text without the lines a `claude-kit-ignore` marker takes out of `check_id`; with `marker_lines` the marker
/// lines go too.
pub fn unmarked(text: &str, check_id: &str, marker_lines: bool) -> String {
    let excluded = marker_excluded_lines(text, check_id);
    if excluded.whole_file {
        return String::new();
    }
    let kept = text.split('\n').enumerate().filter(|(i, line)| !excluded.lines.contains(&(i + 1)) && !(marker_lines && line.contains("claude-kit-ignore")));
    kept.map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}
