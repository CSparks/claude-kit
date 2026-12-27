//! The commits the prompt-time notice (landed-notice) listed for this session that no reply has named
//! (hooks/lib/listed-unnamed.mjs). The closing reply is held once per commit until it names it, whether or not this turn
//! committed anything.

use hook_core::Call;
use hook_reply_rules::announced_landings::{named_in_reply, unannounced};
use hook_reply_rules::landed_commits::Commit;
use hook_reply_rules::stop::{field, turn_store};
use regex::Regex;
use serde_json::{json, Value};

const MAX_SHOWN: usize = 12;
const SHORT_SHA: usize = 7;

pub struct Missed {
    pub alert: String,
    slot: String,
    told: Vec<String>,
}

impl Missed {
    /// Keeps the commits as told, so each holds one stop.
    pub fn record(&self, call: &Call, root: &str) {
        if !self.alert.is_empty() {
            turn_store(call).write(root, &json!({ "told": self.told }), &self.slot);
        }
    }
}

fn strings(state: Option<Value>, key: &str) -> Vec<String> {
    let list = state.as_ref().and_then(|state| state.get(key)).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

pub fn missed_listed(call: &Call, root: &str, named_before: &[String], reply: &str) -> Missed {
    let safe: String = field(call, "session_id").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let slot = format!("land-listed-{safe}");
    let turns = turn_store(call);
    let mut told = strings(turns.read(root, &slot), "told");
    let listed = strings(turns.read(root, &format!("landed-notice-{safe}")), "listed");
    let waived = Regex::new(r"(?i)\[no-?alert(?-u:\b)").is_ok_and(|re| re.is_match(reply));
    let commits: Vec<Commit> = listed.into_iter().filter(|sha| !waived && !told.contains(sha)).map(|sha| Commit { sha, ..Commit::default() }).collect();
    let unnamed = unannounced(commits, named_before);
    let answered: Vec<String> = named_in_reply(unnamed.clone(), reply).into_iter().map(|c| c.sha).collect();
    let missed: Vec<String> = unnamed.into_iter().map(|c| c.sha).filter(|sha| !answered.contains(sha)).collect();
    if missed.is_empty() {
        return Missed { alert: String::new(), slot, told };
    }
    let shown = missed.iter().take(MAX_SHOWN).map(|sha| sha.get(..SHORT_SHA).unwrap_or(sha)).collect::<Vec<_>>().join(", ");
    let alert = format!(
        "\n⚑ LANDING ALERT — the prompt-time notice listed {} commit(s) no reply has named: {shown}.\n  Name each in the reply with what it does, or write \"[no-alert: <reason>]\" (KIT-T2428).\n",
        missed.len()
    );
    told.extend(missed);
    Missed { alert, slot, told }
}
