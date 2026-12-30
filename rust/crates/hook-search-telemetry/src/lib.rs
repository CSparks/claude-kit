//! PostToolUse (Bash|PowerShell|Grep|Glob): one row per search-shaped call to the project's search log
//! (hooks/search-telemetry.mjs, KIT-T285). Observes only.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_shell::judges::search_log::log_search;
use kit_shell::judges::search_shape::classify_calls;
use serde_json::{Map, Value};

mod q_miss;

pub const CHECK: &dyn Check = &SearchTelemetry;

pub struct SearchTelemetry;

impl Check for SearchTelemetry {
    fn name(&self) -> &'static str {
        "search-telemetry"
    }

    fn check_id(&self) -> &'static str {
        "search-log"
    }

    fn run(&self, call: &Call) -> Verdict {
        let rows_of = |input: &Map<String, Value>| classify_calls(call.payload.tool_name(), &Value::Object(input.clone()));
        let mut rows = rows_of(call.payload.tool_input());
        if call.payload.is_second_reading() {
            // Those of the first reading are logged.
            let logged = rows_of(call.payload.written_input());
            rows.retain(|row| !logged.contains(row));
        }
        if rows.is_empty() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        if root.is_empty() {
            return Ok(Answer::pass());
        }
        let turns = tree_changes::turns_of(call);
        let project = jspath::basename(Style::native(), &root).to_string();
        for row in &rows {
            let mut logged = Map::from_iter([("session".to_string(), Value::from(call.payload.session_id()))]);
            logged.extend(row.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
            log_search(&root, &logged, &call.env, call.clock);
            q_miss::note_search(call, &turns, &root, row, &project);
        }
        Ok(Answer::pass())
    }
}
