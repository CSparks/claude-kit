//! `q gates question --draft <file.json>`: every gate of a questionnaire on a draft, `{ "summary", "questions" }` or the
//! questions alone. A pass keeps the summary, which the live call then shows above the dialog; a refusal writes what can
//! be mended beside the draft.

use hook_core::Call;
use hook_dispatch_rules::question_summary_kept::kept_summary_fix;
use hook_dispatch_rules::store_docs::store_docs;
use hook_question_brief_audit::{draft_faults, draft_terms};
use hook_question_gates::{consolidated, judge, Judged};
use kit_store::command::Answer;
use kit_store::dispatch::question_checks::{SUMMARY_KEPT_CHECK, SUMMARY_ONLY_CHECK};
use kit_store::questions::question_brief::brief_problems;
use kit_store::questions::question_summary_only::summary_only_problem;
use kit_store::questions::summary_drafts::{record_summary, summary_store_available, SUMMARY_TTL_MS};
use serde_json::{json, Value};

use crate::judge::event;
use crate::moves::fixed_questions;
use crate::place::{store, Store};
use crate::{failed, refused, Dry};

const MINUTE_MS: i64 = 60_000;
const SHAPE: &str = r#"Give a file of { "summary": "...", "questions": [ { header, question, options: [{ label, description }] } ] }"#;
const SUMMARY_FIX: &str = "write 40+ words of plain summary in the SAME message as the AskUserQuestion call, directly above it (no tool call between): what is being decided, what each option does and costs, your recommendation";
const RESEND: &str = "Dry run before resending: q gates question --draft <file.json> (the same checks, every failure and fix at once).";

fn read(dry: &Dry, file: &str) -> Result<Value, String> {
    let text = dry.text(file)?;
    serde_json::from_str(&text).map_err(|why| why.to_string())
}

/// The refused draft with what can be mended, written beside it. "" when there is nothing to mend.
fn mended(dry: &Dry, file: &str, draft: &Value, questions: &Value) -> String {
    let (fixed, changes) = fixed_questions(questions);
    if changes.is_empty() {
        return String::new();
    }
    let mut copy = draft.clone();
    match copy.as_object_mut() {
        Some(fields) => _ = fields.insert("questions".to_string(), fixed),
        None => copy = fixed,
    }
    let is_json = file.len() >= ".json".len() && file.is_char_boundary(file.len() - ".json".len()) && file[file.len() - ".json".len()..].eq_ignore_ascii_case(".json");
    let target = format!("{}.fixed.json", if is_json { &file[..file.len() - ".json".len()] } else { file });
    let full = kit_base::jspath::resolve(kit_base::jspath::Style::native(), &dry.cwd, &[&target]);
    let text = serde_json::to_string_pretty(&copy).unwrap_or_default() + "\n";
    if let Err(why) = std::fs::write(&full, text) {
        return format!("\nNOTE: the mended copy could not be written to {target}: {why}\n");
    }
    let made: Vec<String> = changes.iter().map(|change| format!("  {change}")).collect();
    format!("\nSKELETON: {target} holds the draft with these fixes made; the other failures above are still the writer's:\n{}\n", made.join("\n"))
}

/// What the audit after the call would hold against the summary.
fn summary_blocks(summary: &str, questions: &Value) -> Vec<(String, String)> {
    let above = |check: &str| format!("{check} (summary above the call)");
    let mut blocks = Vec::new();
    if let Some(problem) = brief_problems(summary, false).first() {
        blocks.push((above("question-brief"), format!("{}\nFix: {SUMMARY_FIX}.", problem.wanted)));
    }
    let off_topic = summary_only_problem(summary);
    if !off_topic.is_empty() {
        blocks.push((above(SUMMARY_ONLY_CHECK), off_topic));
    }
    blocks.extend(draft_faults(summary, questions).into_iter().map(|(check, text)| (above(check), text)));
    blocks
}

/// True where the live call is refused without a kept summary.
fn is_summary_required(call: &Call) -> bool {
    summary_store_available(&call.env) && (call.root().is_empty() || !call.excluded(SUMMARY_KEPT_CHECK, "."))
}

fn passed(dry: &Dry, questions: &Value, summary: Option<&str>, warnings: &[String], context: &[String]) -> String {
    let mut out = "PASS: every PreToolUse questionnaire gate accepts this draft.\n".to_string();
    out.extend(warnings.iter().map(|warning| format!("WARN: {warning}\n")));
    out += &match summary {
        None => format!("NOTE: the draft has no \"summary\", and none is required here. The audit after the call judges it: {SUMMARY_FIX}.\n"),
        Some(summary) if !record_summary(questions, summary, dry.clock.now_ms, &dry.env) => {
            "NOTE: no private kit state folder could be made (lib/private-dir.mjs), so the summary is not kept: write it above the call.\n".to_string()
        }
        Some(_) => format!("NOTE: the summary is kept for {} minutes: the AskUserQuestion call with these same questions shows it to Chris above the dialog, whatever Claude Code stores of the prose above the call. Still write it above the call.\n", SUMMARY_TTL_MS / MINUTE_MS),
    };
    out += "NOTE: question-ready (is the topic ready to ask) reads the live transcript and is not judged here.\n";
    out.extend(context.iter().map(|text| format!("\n{text}\n")));
    out
}

pub fn draft(dry: &Dry, file: &str, _transcript: &str) -> Answer {
    let draft = match read(dry, file) {
        Ok(draft) => draft,
        Err(why) => return failed(format!("q gates question --draft: cannot read {file} as JSON ({why}). {SHAPE}")),
    };
    let questions = if draft.is_array() { &draft } else { &draft["questions"] };
    if questions.as_array().is_none_or(Vec::is_empty) {
        return failed("q gates question --draft: the file holds no questions array".to_string());
    }
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "AskUserQuestion", "tool_input": { "questions": questions }, "cwd": dry.dir });
    let call = match event(dry, &dry.dir, payload, &[]) {
        Ok(call) => call,
        Err(why) => return failed(format!("q gates question --draft: {why}")),
    };
    let Judged { blocks, context, faults } = judge(&call);
    let mut blocks: Vec<(String, String)> = blocks.into_iter().map(|(gate, text)| (gate.to_string(), text)).collect();
    let mut warnings: Vec<String> = faults.iter().map(|(gate, why)| format!("{gate} judged NOTHING of this draft, it failed: {why}")).collect();
    let summary = draft.get("summary").and_then(Value::as_str);
    let Store { root, text } = store(&dry.env, &dry.dir);
    match summary {
        None if is_summary_required(&call) => blocks.push((
            SUMMARY_KEPT_CHECK.to_string(),
            format!("the draft has no \"summary\", so this dry run keeps none and the live call is refused.\nFix: {}.", kept_summary_fix()),
        )),
        None => {}
        Some(summary) => {
            blocks.extend(summary_blocks(summary, questions));
            let docs = store_docs(&dry.env, root.as_deref().unwrap_or(&dry.dir)).unwrap_or_default();
            warnings.extend(Some(draft_terms(summary, questions, &docs)).filter(|note| !note.is_empty()));
        }
    }
    let skipped = if root.is_some() { "" } else { "question-grounded SKIPPED (not applicable): " };
    let mut out = format!("NOTE: {skipped}{text}\n");
    if blocks.is_empty() {
        return Answer { stdout: out + &passed(dry, questions, summary, &warnings, &context), ..Answer::default() };
    }
    let shown: Vec<(&str, String)> = blocks.iter().map(|(gate, text)| (gate.as_str(), text.clone())).collect();
    out += &consolidated(&shown, RESEND, "");
    out.extend(warnings.iter().map(|warning| format!("\n{warning}\n")));
    refused(out + &mended(dry, file, &draft, questions))
}
