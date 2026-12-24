//! The block-triage rule every gate block carries (hooks/lib/block-triage.mjs): in full until the session transcript
//! shows it reached the agent once, then in one line. The caller names the transcript; empty means unknown.

pub const TRIAGE_ANSWERS: [&str; 4] = ["PROCESS FAILURE", "KIT BUG", "KNOWN KIT BUG, FIX IN PROGRESS", "GATE TOO STRICT"];

const FULL_RULE_MARK: &str = "ticket the root cause and a prevention that stops the recurrence";

pub const TRIAGE_LINE: &str = "BLOCK TRIAGE (KIT-D154): in your next reply that carries no questionnaire say which of four this is (never above a questionnaire or its resend: that message holds only the decision, KIT-D204). PROCESS FAILURE (you broke a rule the gate enforces): ticket the root cause and a prevention that stops the recurrence, filed in the claude-kit store by default (KIT-D191: process failures are kit-level, never the session's project). A refusal that already stopped the act (a shell read or tree search refused before it ran) is still your process failure: find its root cause and build a prevention for future agents this turn (KIT-D194); join the open ticket for the same shape, or file one, and dispatch (a subagent reports it to its coordinator); a failure that reached the maintainer still gets a ticket and a fix agent. KIT BUG (the gate misfired, missed or printed too little): ticket it and dispatch the fix agent this turn (KIT-D145). KNOWN KIT BUG, FIX IN PROGRESS: name the open ticket id and the agent working it; no new ticket, no new dispatch. GATE TOO STRICT (the block stopped reasonable work): satisfy it as written, run `gate-strictness mark <check-id> stopped \"<what reasonable work it stopped>\"` so repeat offenders surface as loosen candidates (KIT-D190); never add an exclusion or route around it, and loosening goes to the maintainer first.";

pub const TRIAGE_SHORT: &str = "BLOCK TRIAGE (KIT-D154): say first in your next reply with no questionnaire (KIT-D204) whether this is a PROCESS FAILURE (file it in the kit store), a KIT BUG, a KNOWN KIT BUG, FIX IN PROGRESS, or a GATE TOO STRICT (record it: `gate-strictness mark <check-id> stopped \"<what reasonable work it stopped>\"`; the full rule came with this session's first block). A refusal that already stopped an act that was your process failure still gets a prevention this turn: the open ticket for that shape or a new one, and a dispatch (a subagent tells its coordinator).";

/// Is a line a user-role entry: a tool result or a hook's Stop feedback the agent was shown.
fn shown_entry(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v.get("type").and_then(|t| t.as_str()) == Some("user"))
}

fn rule_shown(transcript: &str) -> bool {
    if transcript.is_empty() {
        return false;
    }
    let Ok(bytes) = std::fs::read(transcript) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    text.contains(FULL_RULE_MARK) && text.split('\n').any(|line| line.contains(FULL_RULE_MARK) && shown_entry(line))
}

pub fn triage_text(transcript: &str) -> &'static str {
    if rule_shown(transcript) {
        TRIAGE_SHORT
    } else {
        TRIAGE_LINE
    }
}

pub fn triage_footer(transcript: &str) -> String {
    format!("\n{}\n", triage_text(transcript))
}

/// The text without either form, the first occurrence of each.
pub fn strip_triage(text: &str) -> String {
    text.replacen(TRIAGE_LINE, "", 1).replacen(TRIAGE_SHORT, "", 1)
}
