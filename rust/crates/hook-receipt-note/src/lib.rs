//! PostToolUse (Agent|Task|Bash|PowerShell): on the main thread, after a hand-back or a call that moves history, the
//! commits of this turn no reply named by sha are listed once each (hooks/receipt-note.mjs, KIT-T1221). Git is asked
//! only then: what landed and whether it is pushed.

use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_reply_rules::announced_landings::unannounced;
use hook_reply_rules::landed_commits::{landed_this_turn, Commit};
use hook_reply_rules::receipt_lines::{commit_line, FILL_LINE};
use hook_reply_rules::turn_transcript::turn_start_of;
use kit_store::transcript::shared;
use regex::Regex;
use serde_json::{json, Value};

pub const CHECK: &dyn Check = &ReceiptNote;

const SLOT: &str = "receipt-note";
const MAX_LISTED: usize = 12;

static MOVES_HISTORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?-u:\b)git(?-u:\b)[^|;&\n]*(?-u:\b)(?:commit|push|merge|cherry-pick|pull|rebase)(?-u:\b)").expect("a fixed pattern")
});

pub struct ReceiptNote;

fn triggers(call: &Call) -> bool {
    match call.payload.tool_name() {
        "Agent" | "Task" => true,
        "Bash" | "PowerShell" => MOVES_HISTORY.is_match(call.payload.command()),
        _ => false,
    }
}

fn note_text(call: &Call, root: &str, fresh: &[Commit]) -> String {
    let mut lines = vec![format!("RECEIPT (KIT-T1221): {} commit(s) landed this turn, none named in a reply yet. Name each sha in the closing reply:", fresh.len())];
    lines.extend(fresh.iter().take(MAX_LISTED).map(|c| commit_line(root, c, &call.env)));
    if fresh.len() > MAX_LISTED {
        lines.push(format!("  …+{} more (t receipt lists them)", fresh.len() - MAX_LISTED));
    }
    lines.push(FILL_LINE.to_string());
    lines.join("\n")
}

impl Check for ReceiptNote {
    fn name(&self) -> &'static str {
        SLOT
    }

    fn check_id(&self) -> &'static str {
        SLOT
    }

    /// A listing asks git for each checkout's commits and whether each is pushed; every other call starts nothing.
    fn budget_for(&self, call: &Call) -> Budget {
        if triggers(call) { Budget { ms: 3000, starts: 20 } } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        if !triggers(call) || !call.agent().is_empty() || !call.adopted() {
            return Ok(Answer::pass());
        }
        // The shared reading takes in only the lines added since the last ask.
        let Some(digest) = shared(&call.env, call.payload.text("transcript_path")) else { return Ok(Answer::pass()) };
        let turn_start = turn_start_of(&digest).turn_start_ms;
        if turn_start == 0 {
            return Ok(Answer::pass());
        }
        let (turns, root) = (tree_changes::turns_of(call), call.root());
        let earlier = turns.read(&root, SLOT).unwrap_or(Value::Null);
        let mut shown: Vec<String> = Vec::new();
        if earlier["turnStartMs"].as_i64() == Some(turn_start) {
            shown.extend(earlier["shown"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
        }
        let mut fresh = unannounced(landed_this_turn(&root, turn_start, &call.env), digest.shas_named_before());
        fresh.retain(|c| !shown.contains(&c.sha));
        if fresh.is_empty() {
            return Ok(Answer::pass());
        }
        shown.extend(fresh.iter().map(|c| c.sha.clone()));
        turns.write(&root, &json!({ "turnStartMs": turn_start, "shown": shown }), SLOT);
        Ok(Answer::pass().context(note_text(call, &root, &fresh)))
    }
}
