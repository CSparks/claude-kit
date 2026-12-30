//! Machine-level notes another tool left on disk: a data push that did not land (hooks/lib/data-sync-alert.mjs) and
//! the tests a publish still owes (scripts/publish-followup.mjs).

use hook_core::Call;
use hook_reply_rules::asked_page::PageWait;
use kit_base::jspath::{self, Style};
use kit_base::runtime_path::runtime_root;
use kit_broker::lock::pid_alive;
use serde_json::Value;

use crate::budget::starts_block;

const NAMES_SHOWN: usize = 6;
const RERUN: &str = "npm run publish:followup";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The trimmed text of an alert file under `~/.claude`, or under the folder `over` names; `None` when there is none.
pub fn pending_alert(call: &Call, over: &str, folder: &str) -> Option<String> {
    let home = call.env.non_empty(over).map_or_else(|| join(&[&call.env.home_dir(), ".claude", folder]), str::to_string);
    let bytes = std::fs::read(join(&[&home, "alert.txt"])).ok()?;
    let text = kit_base::jstext::trim(&String::from_utf8_lossy(&bytes)).to_string();
    (!text.is_empty()).then_some(text)
}

pub fn data_sync(call: &Call) -> Option<String> {
    pending_alert(call, "CLAUDE_KIT_DATA_SYNC_HOME", "data-sync").map(|line| format!("!! {line}"))
}

/// Another program has the port of the kit's web page.
pub fn page_wait(call: &Call) -> Option<String> {
    PageWait::read(&call.env).filter(|wait| pid_alive(wait.by.into())).map(|wait| format!("!! {}", wait.line()))
}

fn names(files:&[&str]) -> String {
    let shown = files.iter().take(NAMES_SHOWN).copied().collect::<Vec<_>>().join(", ");
    if files.len() > NAMES_SHOWN {
        format!("{shown}, ... ({} in all)", files.len())
    } else {
        shown
    }
}

fn line_of(record: &Value) -> Option<String> {
    let text = |name: &str| match record.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => "undefined".to_string(),
    };
    let list = |name: &str| record.get(name).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>());
    let owed = format!("{} test file(s) owed by publish {}", list("files")?.len(), text("sha"));
    Some(match record.get("state").and_then(Value::as_str) {
        Some("passed") => format!("PUBLISH FOLLOW-UP passed: {owed} ran green at {}", text("finishedAt")),
        Some("failed") => format!(
            "!! PUBLISH FOLLOW-UP FAILED (blocks the next publish): {} of {owed}. Fix, commit, run `{RERUN}`.",
            names(&list("failed")?)
        ),
        _ if record.get("pid").and_then(Value::as_i64).is_some_and(|pid| pid > 0 && pid_alive(pid)) => {
            format!("PUBLISH FOLLOW-UP running (pid {} since {}): {owed}", text("pid"), text("startedAt"))
        }
        _ => format!("!! PUBLISH FOLLOW-UP never finished (blocks the next publish): {owed}. Run `{RERUN}`."),
    })
}

pub fn publish_follow_up(call: &Call) -> Option<String> {
    let bytes = std::fs::read(join(&[&runtime_root(&call.env), "publish-followup.json"])).ok()?;
    let line = line_of(&serde_json::from_slice(&bytes).ok()?)?;
    Some(if starts_block(&line) { line } else { format!("--- {line}") })
}
