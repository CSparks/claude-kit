//! The texts the audit sends (hooks/lib/question-audit.mjs, question-wait-audit.mjs, question-explain-audit.mjs).

use hook_reply_rules::question_bundle::Bundle;
use hook_reply_rules::wait_offer::Offer;
use kit_store::exclusions::exclude_footer;
use kit_store::questions::question_brief::{brief_rule, word_count};
use kit_store::tickets::gate_tokens::{BUNDLE_CHECKED, WAIT_CHECKED};

use crate::{head, headers, narration_only, Found, BRIEF_CHECK, BUNDLE_CHECK, WAIT_CHECK};

const BLOCK_CHARS: usize = 400;
const MAX_QUOTED: usize = 200;
const WAIT_MAX_SECONDS: u32 = hook_reply_rules::wait_offer::WAIT_MAX_SECONDS;
const NARRATION_NOTE: &str = "  Only narration blocks were recorded above the call: Claude Code stored the prose written above it as a short rewrite, and the maintainer saw only that copy. The writer does not choose this form: prose written as reply text above a tool call can be stored as a narration rewrite (KIT-T1747), and the copy cannot be told apart from a status line, so a narration-only summary fails at any length (KIT-D182).";
const NARRATION_REMEDY: &str = "Restate the whole summary (what was decided, what each option did and cost, the recommendation, his answer) in the closing reply of this turn, a message with no tool call: Claude Code stores a closing reply whole. Say there whether his answer still holds; if it may not, re-ask after it. Next time prevent it: put the summary in the draft and run q gates question --draft <file.json> before the call; a pass is shown to him above the dialog when the call carries the same questions (KIT-T1875).";

fn one(found: &Found) -> String {
    let blocks = &found.turn.blocks;
    let read = blocks.iter().map(|b| {
        let kind = if b.kind == "narration" { "narration" } else { "text" };
        let flat = b.text.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("    [{kind}, {} words] \"{}\"", word_count(&b.text), head(&flat, BLOCK_CHARS))
    });
    let mut lines = vec![format!("Questionnaire \"{}\": the summary above it is missing, too short, or stored only as a narration copy", headers(found))];
    lines.extend(found.problems.iter().map(|p| format!("  - {}: {}", p.part, p.wanted)));
    lines.push(format!(
        "  Counted {} words in {} block{}: every text and narration block directly above the call, back to the previous tool call or answer (nothing above that counts).{}",
        found.words,
        blocks.len(),
        if blocks.len() == 1 { "" } else { "s" },
        if blocks.is_empty() { "" } else { " Blocks counted, oldest first:" },
    ));
    lines.extend(read);
    if narration_only(&found.turn) {
        lines.push(NARRATION_NOTE.to_string());
    }
    lines.join("\n")
}

pub(crate) fn brief(thin: &[&Found], filing_note: &str, transcript: &str) -> String {
    let remedy = if thin.iter().all(|a| narration_only(&a.turn)) {
        NARRATION_REMEDY.to_string()
    } else {
        format!("Write the summary now, in the same message as the call and directly above it ({}), then re-ask (or tell him what changed) so the answer rests on it. A re-ask, and a resend after a block, needs its own whole summary (KIT-T1465).", brief_rule())
    };
    let mut lines = vec!["PROCESS FAILURE. Question-brief audit (KIT-D153, KIT-D182): the questionnaire already reached the maintainer without a plain summary above it.".to_string()];
    lines.extend(thin.iter().map(|f| one(f)));
    lines.push(remedy);
    if !filing_note.is_empty() {
        lines.push(filing_note.to_string());
    }
    lines.push(exclude_footer(BRIEF_CHECK, transcript));
    lines.join("\n")
}

pub(crate) fn waits(found: &[&Found], transcript: &str) -> String {
    wait_faults(&found.iter().flat_map(|f| &f.offers).collect::<Vec<_>>(), transcript)
}

pub(crate) fn wait_faults(offers: &[&Offer], transcript: &str) -> String {
    if offers.is_empty() {
        return String::new();
    }
    let mut lines = vec![format!("Question-wait audit (KIT-T1480): the summary above a questionnaire offers the maintainer a wait over {WAIT_MAX_SECONDS} seconds to accept, with no recorded time budget behind it.")];
    lines.extend(offers.iter().map(|o| format!("  \"{}\" ({} s) — \"{}\"", o.phrase, o.seconds, head(&o.unit, MAX_QUOTED))));
    lines.push(format!("Say it again without recommending the wait (recommend the option that removes it), or name his recorded time budget (q fts <terms>) in {} in the question text, then re-ask.", WAIT_CHECKED.form));
    lines.push(exclude_footer(WAIT_CHECK, transcript));
    lines.join("\n")
}

pub(crate) fn bundles(found: &[&Found], transcript: &str) -> String {
    bundle_faults(&found.iter().flat_map(|f| &f.bundles).collect::<Vec<_>>(), transcript)
}

pub(crate) fn bundle_faults(problems: &[&(Bundle, Vec<String>)], transcript: &str) -> String {
    if problems.is_empty() {
        return String::new();
    }
    let mut lines = vec!["Question-bundle audit (RDG-D176): an option bundles several decisions and the summary above the questionnaire does not explain each part.".to_string()];
    lines.extend(problems.iter().map(|(b, unnamed)| {
        let why = if unnamed.is_empty() {
            let said = if b.count == 0 { String::new() } else { format!(", the label says {}", b.count) };
            format!("its parts cannot be told apart ({} listed{said})", b.parts.len())
        } else {
            format!("the summary never names: {}", unnamed.join(" | "))
        };
        format!("  \"{}\" ({}): {why}", b.label, b.header)
    }));
    lines.push("Say again, in the summary, what each part is in plain words, what it does and costs, then re-ask; or split the bundle into one question per decision.".to_string());
    lines.push(format!("When the label is one decision on purpose, add {} to the question text.", BUNDLE_CHECKED.form));
    lines.push(exclude_footer(BUNDLE_CHECK, transcript));
    lines.join("\n")
}

pub(crate) fn terms(terms: &[&str]) -> String {
    if terms.is_empty() {
        return String::new();
    }
    format!("Question-terms note (RDG-D176, advisory): the questions use these terms and no sentence of the summary mentions them: {}. If the maintainer has not been told what one means, define it in the summary with a project example and re-ask.", terms.join(", "))
}
