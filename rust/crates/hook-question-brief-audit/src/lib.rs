//! PostToolUse (AskUserQuestion) and Stop (hooks/question-brief-audit.mjs): the after-the-call audit of the summary
//! above a questionnaire. PostToolUse reports a fault as context; Stop holds the turn for one no audit has seen. Each
//! audited call is recorded so it is judged once. PostToolUse also names an answer that rejects its question.

mod messages;
mod rejected;
mod terms;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_dispatch_rules::question_standalone::standalone_problems;
use hook_dispatch_rules::store_docs::{store_docs, StoreDoc};
use hook_reply_rules::filing::{file_process_failure, filing};
use hook_reply_rules::question_audits::{audited_calls, record_audit};
use hook_reply_rules::question_bundle::{bundle_shortfalls, bundled_options, has_bundle_checked, unnamed_parts, Bundle};
use hook_reply_rules::question_text::{list, whole};
use hook_reply_rules::stop::{calls, digest, set};
use hook_reply_rules::wait_offer::{has_wait_checked, wait_offers, Offer};
use kit_base::paths::project_name;
use kit_store::dispatch::turn_text::{turn_of, TurnText};
use kit_store::questions::question_brief::{brief_problems, word_count, BriefProblem};
use kit_store::questions::question_summary_only::{off_topic_lines, summary_only_audit_message};
use kit_store::transcript::{Digest, Entry};
use serde_json::{json, Value};

pub const CHECK: &dyn Check = &QuestionBriefAudit;

const BRIEF_CHECK: &str = "question-brief";
const BUNDLE_CHECK: &str = "question-bundle";
const WAIT_CHECK: &str = "question-wait";
const SUMMARY_ONLY_CHECK: &str = "question-summary-only";
const TOOLS: [&str; 2] = ["AskUserQuestion", "request_user_input"];
const SHOWN_HEADER_CHARS: usize = 120;

/// What the audit found wrong with one call.
pub(crate) struct Found {
    pub questions: Value,
    pub turn: TurnText,
    pub words: usize,
    pub problems: Vec<BriefProblem>,
    pub offers: Vec<Offer>,
    pub bundles: Vec<(Bundle, Vec<String>)>,
    pub terms: Vec<String>,
    pub off_topic: Vec<String>,
}

impl Found {
    fn blocks(&self) -> bool {
        !self.problems.is_empty() || !self.offers.is_empty() || !self.bundles.is_empty()
    }

    fn says_something(&self) -> bool {
        self.blocks() || !self.terms.is_empty() || !self.off_topic.is_empty()
    }
}

pub(crate) fn head(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

pub(crate) fn narration_only(turn: &TurnText) -> bool {
    !turn.blocks.is_empty() && turn.blocks.iter().all(|b| b.kind == "narration")
}

fn enabled(call: &Call, root: &str, check: &str) -> bool {
    root.is_empty() || !call.excluded(check, ".")
}

/// The judgement of one call's summary; `None` when the call cannot be audited yet.
fn audit(call: &Call, root: &str, digest: &Digest, id: &str, questions: &Value) -> Option<Found> {
    if list(questions).is_empty() {
        return None;
    }
    let mut turn = turn_of(digest, Some(id), true)?;
    let shown = digest.entries.iter().find_map(|entry| match entry {
        Entry::Shown { call_id, summary } if call_id == id => Some(summary.clone()),
        _ => None,
    });
    let mut narration_accepted = false;
    let problems = match shown.filter(|s| !s.is_empty() && brief_problems(s, false).is_empty()) {
        Some(summary) => {
            turn.prose = summary;
            Vec::new()
        }
        None => {
            narration_accepted = narration_only(&turn) && word_count(&turn.prose) > 0 && standalone_problems(questions).is_empty();
            if narration_accepted { Vec::new() } else { brief_problems(&turn.prose, narration_only(&turn)) }
        }
    };
    let asked: Vec<String> = list(questions).iter().map(|q| whole(q)).collect();
    let checked = has_wait_checked(&format!("{} {}", turn.prose, asked.join(" ")));
    let offers = if enabled(call, root, WAIT_CHECK) && !checked { wait_offers(&turn.prose) } else { Vec::new() };
    let explained = enabled(call, root, BUNDLE_CHECK) && problems.is_empty() && !narration_accepted;
    let (bundles, terms) = if explained { (unexplained_bundles(&turn.prose, questions), terms_of(call, root, &turn.prose, questions)) } else { Default::default() };
    let off_topic = if enabled(call, root, SUMMARY_ONLY_CHECK) { off_topic_lines(&turn.prose) } else { Vec::new() };
    let words = word_count(&turn.prose);
    Some(Found { questions: questions.clone(), turn, words, problems, offers, bundles, terms, off_topic })
}

/// The bundles whose parts the summary does not all name, each with the parts it lacks.
fn unexplained_bundles(prose: &str, questions: &Value) -> Vec<(Bundle, Vec<String>)> {
    let open: Vec<Value> = list(questions).iter().filter(|q| !has_bundle_checked(&whole(q))).cloned().collect();
    let open = Value::Array(open);
    let unlisted: Vec<String> = bundle_shortfalls(bundled_options(&open)).into_iter().map(|b| b.label).collect();
    let judged = bundled_options(&open).into_iter().map(|b| {
        let unnamed = unnamed_parts(&b, prose);
        (b, unnamed)
    });
    judged.filter(|(b, unnamed)| !unnamed.is_empty() || unlisted.contains(&b.label)).collect()
}

/// What the audit would hold against a draft summary, before its questionnaire is sent: the check and its text.
pub fn draft_faults(summary: &str, questions: &Value) -> Vec<(&'static str, String)> {
    let asked: Vec<String> = list(questions).iter().map(whole).collect();
    let checked = has_wait_checked(&format!("{summary} {}", asked.join(" ")));
    let offers = if checked { Vec::new() } else { wait_offers(summary) };
    let bundles = unexplained_bundles(summary, questions);
    let faults = [
        (WAIT_CHECK, messages::wait_faults(&offers.iter().collect::<Vec<_>>(), "")),
        (BUNDLE_CHECK, messages::bundle_faults(&bundles.iter().collect::<Vec<_>>(), "")),
    ];
    faults.into_iter().filter(|(_, text)| !text.is_empty()).collect()
}

/// The note on terms the summary leaves unexplained, "" when it explains all.
pub fn draft_terms(summary: &str, questions: &Value, docs: &[StoreDoc]) -> String {
    let found = terms::unexplained(summary, questions, docs);
    messages::terms(&found.iter().map(String::as_str).collect::<Vec<_>>())
}

fn terms_of(call: &Call, root: &str, prose: &str, questions: &Value) -> Vec<String> {
    let docs = store_docs(&call.env, root).unwrap_or_default();
    terms::unexplained(prose, questions, &docs)
}

fn audited(call: &Call, root: &str, asked: &[(String, Value)]) -> Vec<Found> {
    let done = audited_calls(&call.env);
    let pending: Vec<&(String, Value)> = asked.iter().filter(|(id, _)| !id.is_empty() && !done.contains(id)).collect();
    let Some(digest) = (!pending.is_empty()).then(|| digest(call)).flatten() else {
        return Vec::new();
    };
    let project = project_name(root);
    let mut results = Vec::new();
    for (id, questions) in pending {
        let Some(found) = audit(call, root, &digest, id, questions) else { continue };
        let mut parts: Vec<String> = found.problems.iter().map(|p| p.part.to_string()).collect();
        parts.extend((!found.offers.is_empty()).then(|| WAIT_CHECK.to_string()));
        parts.extend((!found.bundles.is_empty()).then(|| BUNDLE_CHECK.to_string()));
        record_audit(&call.env, call.clock.now_ms, call.payload.session_id(), &project, Some(id), &parts);
        if found.says_something() {
            results.push(found);
        }
    }
    results
}

fn headers(found: &Found) -> String {
    let named = list(&found.questions).iter().filter_map(|q| {
        ["header", "question"].iter().find_map(|key| q.get(*key).and_then(Value::as_str).filter(|v| !v.is_empty()))
    });
    named.collect::<Vec<_>>().join(" / ")
}

/// Files a thin summary and gives the sentence that names the filing.
fn file_thin(call: &Call, root: &str, thin: &[&Found]) -> String {
    let project = Some(project_name(root)).filter(|p| !p.is_empty()).unwrap_or_else(|| "unknown project".to_string());
    let joined = thin.iter().map(|r| headers(r)).collect::<Vec<_>>().join("; ");
    let shown = head(&joined, SHOWN_HEADER_CHARS);
    let session = call.payload.session_id();
    let kinds = |r: &Found| {
        let kinds: Vec<&str> = r.turn.blocks.iter().map(|b| if b.kind == "narration" { "narration" } else { "text" }).collect();
        if kinds.is_empty() { "none".to_string() } else { kinds.join(",") }
    };
    let detail: Vec<String> = thin.iter().map(|r| format!("{} words in {} block(s), kinds {}", r.words, r.turn.blocks.len(), kinds(r))).collect();
    let mut arguments = filing(
        BRIEF_CHECK,
        Some(session).filter(|s| !s.is_empty()),
        format!("PROCESS FAILURE ({project}): a questionnaire reached the maintainer with no plain summary he could read above it (\"{shown}\")"),
        format!("question-brief audit (KIT-D153, KIT-D182): {}", detail.join("; ")),
        &project,
    );
    if thin.iter().all(|r| narration_only(&r.turn)) {
        let words: Vec<String> = thin.iter().map(|r| r.words.to_string()).collect();
        let who = if session.is_empty() { "nosession" } else { session };
        let text = format!("{project}, session {who}, questionnaire \"{shown}\", {} words stored as narration", words.join(" + "));
        arguments["recurrence"] = json!({ "key": format!("process-failure:{BRIEF_CHECK}:narration-only"), "text": text });
    }
    file_process_failure(call, arguments)
}

fn file_off_topic(call: &Call, root: &str, lines: &[String]) -> String {
    let project = Some(project_name(root)).filter(|p| !p.is_empty()).unwrap_or_else(|| "unknown project".to_string());
    let arguments = filing(
        SUMMARY_ONLY_CHECK,
        Some(call.payload.session_id()).filter(|s| !s.is_empty()),
        format!("PROCESS FAILURE ({project}): the message carrying a questionnaire reported on the work instead of only the decision (KIT-D204)"),
        format!("question-summary-only audit: {}", lines.join(" | ")),
        &project,
    );
    file_process_failure(call, arguments)
}

fn report(call: &Call, root: &str, found: &[&Found]) -> String {
    let transcript = call.transcript();
    let thin: Vec<&Found> = found.iter().copied().filter(|r| !r.problems.is_empty()).collect();
    let off_topic: Vec<String> = found.iter().flat_map(|r| r.off_topic.iter().cloned()).collect();
    let mut sections = Vec::new();
    if !thin.is_empty() {
        sections.push(messages::brief(&thin, &file_thin(call, root, &thin), &transcript));
    }
    if !off_topic.is_empty() {
        sections.push(summary_only_audit_message(&off_topic, &file_off_topic(call, root, &off_topic)));
    }
    sections.push(messages::waits(found, &transcript));
    sections.push(messages::bundles(found, &transcript));
    let mut terms: Vec<&str> = Vec::new();
    for term in found.iter().flat_map(|r| &r.terms) {
        if !terms.contains(&term.as_str()) {
            terms.push(term);
        }
    }
    sections.push(messages::terms(&terms));
    sections.retain(|s| !s.is_empty());
    sections.join("\n\n")
}

pub struct QuestionBriefAudit;

impl Check for QuestionBriefAudit {
    fn name(&self) -> &'static str {
        "question-brief-audit"
    }

    fn check_id(&self) -> &'static str {
        BRIEF_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        let stop = call.event() == Event::Stop;
        let asked: Vec<(String, Value)> = if stop {
            if set(call, "stop_hook_active") {
                return Ok(Answer::pass());
            }
            let turn = calls(call, &TOOLS).into_iter().filter(|c| !c.denied);
            turn.map(|c| (c.id.as_str().unwrap_or("").to_string(), c.input.get("questions").cloned().unwrap_or_default())).collect()
        } else if TOOLS.contains(&call.payload.tool_name()) {
            vec![(call.payload.tool_use_id().to_string(), call.payload.tool_input().get("questions").cloned().unwrap_or_default())]
        } else {
            Vec::new()
        };
        if asked.is_empty() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        if !root.is_empty() && call.excluded(BRIEF_CHECK, ".") {
            return Ok(Answer::pass());
        }
        let found = audited(call, &root, &asked);
        let judged: Vec<&Found> = found.iter().filter(|r| !stop || r.blocks()).collect();
        let audit = if judged.is_empty() { String::new() } else { report(call, &root, &judged) };
        if stop {
            return Ok(if audit.is_empty() { Answer::pass() } else { Answer::refuse(audit) });
        }
        let told = [rejected::note(call), audit].into_iter().filter(|text| !text.is_empty());
        Ok(told.fold(Answer::pass(), Answer::context))
    }
}
