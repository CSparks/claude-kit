//! The `capability-table-stale` check of the dispatch gate (hooks/lib/capability-stale.mjs). An unreadable capability
//! table is an error the gate refuses on; it gives no reminder.

use std::io;

use kit_base::clock::Clock;
use kit_base::jspath::{self, Style};
use kit_base::local_date::local_date;
use kit_base::time::MS_PER_DAY;
use kit_base::Env;
use kit_store::dispatch::dispatch_broker::declared_paths;
use kit_store::tickets::dispatch_ladder::ladder_root;
use kit_store::tickets::gate_tokens::{model_refresh_form, MODEL_REFRESH};
use kit_store::tickets::js_text::date_parse;
use kit_store::tickets::model_refresh_paths::{refresh_path_allowed, refresh_paths_tag};
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

use crate::context::Dispatch;
use crate::model_lineup::{capability_status, Status};

pub const STALE_TABLE_CHECK: &str = "capability-table-stale";
pub const REFRESH_JOB: &str = "research";
pub const STALE_WARN_LEAD_DAYS: i64 = 2;
const WARNED_SLOT: &str = "capability-stale-warned";

pub fn refresh_note(date: &str) -> String {
    format!("research/models-capability-{date}.md")
}

/// Is this dispatch the exempt reassessment.
pub fn refresh_dispatch(call: &Dispatch) -> bool {
    let Some(date) = MODEL_REFRESH.regex().and_then(|r| r.captures(call.prompt)).map(|c| c[1].to_string()) else { return false };
    if call.job() != REFRESH_JOB || !call.prompt.contains(&refresh_note(&date)) {
        return false;
    }
    declared_paths(call.prompt, ladder_root(call.env, call.kit_root)).is_some_and(|paths| paths.iter().all(|p| refresh_path_allowed(p)))
}

pub fn stale_state(status: &Status) -> Option<&'static str> {
    if status.stale {
        return Some("stale");
    }
    status.age_days.filter(|age| *age >= status.refresh_days as i64 - STALE_WARN_LEAD_DAYS).map(|_| "near")
}

/// The local date of the first day a row of this age blocks, empty with no evidence date.
pub fn block_day(status: &Status, utc_offset_secs: i32) -> String {
    date_parse(&status.as_of).map_or_else(String::new, |at| local_date(Clock::fixed(at + (status.refresh_days as i64 + 1) * MS_PER_DAY, utc_offset_secs)))
}

/// The lines that clear the block: paste-ready tags, then the steps in order.
pub fn refresh_steps(date: &str, env: &Env, kit_root: &str) -> Vec<String> {
    let script = |name: &str| format!("node {}", jspath::join(Style::native(), &[ladder_root(env, kit_root), "scripts", name]));
    vec![
        format!("To clear it, in this order (today's local date is {date}):"),
        format!("  1. Dispatch the reassessment agent with these tags: [job: {REFRESH_JOB}] {} {}", model_refresh_form(date), refresh_paths_tag()),
        format!("     and a brief that names {}. The tag date must equal the date in that file name; every [paths:]", refresh_note(date)),
        "     entry must begin with research/ or .ai/decisions/ (with the slash: a bare .ai/decisions fails) or be .ai/config.yml or .ai/model-lineup.json.".to_string(),
        format!("  2. The agent writes {} first: a table with Job and Basis columns, one graded row per job.", refresh_note(date)),
        format!("  3. Then, on the same local date: {} (it refuses to run until that note exists).", script("model-refresh.mjs")),
        format!("  4. Re-date the rows the evidence confirms: {} redate {date} <job,job|all>", script("job-capability.mjs")),
        "  5. If a newer model landed, accept the proposed decision in .ai/decisions/ and move dispatch.aliases in .ai/config.yml.".to_string(),
        "The reassessment is the only dispatch this check lets through; like any work it needs the maintainer's signed bill of work.".to_string(),
    ]
}

/// `(for_chris, for_session)`: the prompt notice for a table in `state` ("near" or "stale").
pub fn stale_notice(state: &str, status: &Status, clock: Clock, env: &Env, kit_root: &str) -> (String, String) {
    let for_chris = if state == "stale" {
        "Model table out of date: every agent dispatch is refused until the weekly model reassessment runs. It needs a signed bill of work; sign it to unblock agents.".to_string()
    } else {
        let age = status.age_days.map_or_else(|| "null".to_string(), |a| a.to_string());
        format!("Model table due: from {} every agent dispatch is refused until the weekly model reassessment runs (table {age} days old, limit {}). It needs a signed bill of work; sign it before then.", block_day(status, clock.utc_offset_secs), status.refresh_days)
    };
    let mut lines = vec![format!("capability table: {for_chris}")];
    lines.extend(refresh_steps(&local_date(clock), env, kit_root));
    (for_chris, lines.join("\n"))
}

/// An error means the capability table cannot be read; the dispatch is then refused.
pub fn stale_block(call: &Dispatch, footer: &str, clock: Clock) -> io::Result<Option<String>> {
    let status = capability_status(call.env, call.kit_root, clock.now_ms)?;
    if !status.stale || refresh_dispatch(call) {
        return Ok(None);
    }
    let mut lines = vec!["BLOCKED: the model capability table is stale (KIT-T339).".to_string()];
    lines.extend(status.reasons.iter().map(|r| format!("  - {r}")));
    lines.push(String::new());
    lines.push("Dispatch routes by cost and capability per model; a stale table routes by guesswork.".to_string());
    lines.extend(refresh_steps(&local_date(clock), call.env, call.kit_root));
    lines.push(String::new());
    lines.push(footer.to_string());
    Ok(Some(lines.join("\n")))
}

/// The reminder, the first time this session sees a near-stale table.
pub fn stale_warning(turns: &TurnStore, session: &str, root: &str, clock: Clock, env: &Env, kit_root: &str) -> Option<String> {
    // A reminder, not a refusal: an unreadable table is `stale_block`'s to refuse.
    let status = capability_status(env, kit_root, clock.now_ms).ok()?;
    if stale_state(&status) != Some("near") {
        return None;
    }
    let mut warned: Map<String, Value> = turns.read(root, WARNED_SLOT).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let key = if session.is_empty() { "unknown" } else { session };
    if warned.get(key).is_some_and(|v| v.as_i64() != Some(0) && !v.is_null()) {
        return None;
    }
    warned.insert(key.to_string(), Value::from(clock.now_ms));
    turns.write(root, &Value::Object(warned), WARNED_SLOT);
    let age = status.age_days.map_or_else(|| "null".to_string(), |a| a.to_string());
    let mut lines = vec![format!(
        "capability table: WARNING: row \"{}\" evidence {} is {age} days old; from {} every dispatch is blocked (period {} days, KIT-T339).",
        status.oldest_job,
        status.as_of,
        block_day(&status, clock.utc_offset_secs),
        status.refresh_days
    )];
    lines.extend(refresh_steps(&local_date(clock), env, kit_root));
    Some(lines.join("\n"))
}
