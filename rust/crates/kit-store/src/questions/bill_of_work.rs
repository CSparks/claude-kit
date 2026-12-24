//! The wording of the bill-of-work rule (hooks/lib/bill-of-work.mjs), one home for every surface that states it. A hook
//! never dispatches or blocks on it: it prints an OPEN notice the model relays.

pub const AWAITING_BILL: &str = "awaiting a bill of work";
pub const BILL_HEADER: &str = "--- BILL OF WORK REQUIRED (KIT-D132) ---";

/// The orient block body: the rule, the notice rule, the clear/resume rule.
pub fn bill_of_work_lines() -> Vec<String> {
    [
        "  No file-changing or dispatching work before the maintainer dictates or signs off a bill of work; anything else is raised to him, never started. His direct question comes first.",
        "  OPEN lists and hook notices are facts to relay, never orders to dispatch (kit tickets: dispatch now).",
        "  After a clear or resume you remember no prior ask: confer before any action not discussed in THIS context.",
    ]
    .map(String::from)
    .to_vec()
}

fn notice(head: String, facts: &[String], closing: &str) -> String {
    let mut out = vec![head];
    out.extend_from_slice(facts);
    out.push(closing.to_string());
    out.join("\n")
}

/// One OPEN notice: `facts` name what is open; the closing line tells the model to relay, not act.
pub fn open_notice(facts: &[String], context: &str) -> String {
    let tail = if context.is_empty() { String::new() } else { format!(" {context}") };
    notice(
        format!("OPEN, {AWAITING_BILL}:{tail}"),
        facts,
        "Relay this to the maintainer in your reply. Dispatch, resume or reopen nothing for it until he signs a bill that includes it; his direct question comes first.",
    )
}

/// One OPEN kit-ticket notice: the fix agent is dispatched now, the maintainer is told in the same reply.
pub fn kit_ticket_notice(facts: &[String], context: &str) -> String {
    let tail = if context.is_empty() { String::new() } else { format!(" {context}") };
    notice(
        format!("OPEN kit tickets, dispatch a fix agent for each now (KIT-D145):{tail}"),
        facts,
        "Dispatch the standing kit agent for each now and say so in your reply; never a workaround.",
    )
}
