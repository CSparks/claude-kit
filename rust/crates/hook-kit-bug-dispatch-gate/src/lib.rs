//! Stop (hooks/kit-bug-dispatch-gate.mjs): a high or critical kit ticket the session saw and dispatched nobody for is
//! listed once per distinct set. It never blocks.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{digest, session, set};
use kit_store::cache::say_once;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::bill_of_work::kit_ticket_notice;
use kit_store::tickets::kit_bugs::{open_bugs_among, KitBug, CLAIM_TTL_MS};
use kit_store::transcript::Digest;

pub const CHECK: &dyn Check = &KitBugDispatchGate;

const CHECK_ID: &str = "kit-bug-dispatch";
const TITLE_SHOWN_UNITS: usize = 100;

pub struct KitBugDispatchGate;

/// A dispatch counts for the session's life, a hand-off while it is inside the claim window or carries no time.
fn dispatched(digest: &Digest, id: &str, now_ms: i64) -> bool {
    let fresh = |at: &Option<i64>| at.is_none_or(|at| now_ms - at < CLAIM_TTL_MS);
    digest.dispatched_ids.iter().any(|token| token.contains(id)) || digest.handoff_ids.iter().any(|(token, at)| fresh(at) && token.contains(id))
}

fn fact(bug: &KitBug) -> String {
    let title: Vec<u16> = bug.title.encode_utf16().take(TITLE_SHOWN_UNITS).collect();
    format!("  {} [{}] {}", bug.id, bug.priority, String::from_utf16_lossy(&title))
}

impl Check for KitBugDispatchGate {
    fn name(&self) -> &'static str {
        "kit-bug-dispatch-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !set(call, "transcript_path") {
            return Ok(Answer::pass());
        }
        let digest = digest(call).ok_or("the transcript could not be read")?;
        let now = call.clock.now_ms;
        let waiting: Vec<&str> = digest.named_ids.iter().map(String::as_str).filter(|id| !dispatched(&digest, id, now)).collect();
        let mut open = match open_bugs_among(&call.env, now, &waiting) {
            Ok(open) => open,
            Err(why) => return Ok(Answer::pass().note(&say_once(&call.env, &session(call), &why).unwrap_or_default())),
        };
        let root = call.root();
        open.retain(|b| matches!(b.priority.as_str(), "critical" | "high") && !b.queued && !path_excluded(&root, CHECK_ID, &b.id));
        if open.is_empty() {
            return Ok(Answer::pass());
        }
        let ids = open.iter().map(|b| b.id.as_str()).collect::<Vec<_>>().join(",");
        if !first_sighting(&format!("kit-bug-dispatch-{}", session(call)), &ids, &call.env) {
            return Ok(Answer::pass());
        }
        let facts: Vec<String> = open.iter().map(fact).collect();
        let notice = kit_ticket_notice(&facts, &format!("{} high/critical kit ticket(s) seen this session have no fix agent.", open.len()));
        Ok(Answer::pass().note(&format!("\n{notice}\n{}", exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
