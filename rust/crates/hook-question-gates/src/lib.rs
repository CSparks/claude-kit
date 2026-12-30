//! PreToolUse (AskUserQuestion) (hooks/question-gates.mjs): every questionnaire gate in one hook, refusing once with
//! every failure and its fix. A call that passes shows the kept dry-run summary above the dialog.

mod form;
mod patterns;
mod store;

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::question_summary_kept::kept_summary_problem;
use hook_dispatch_rules::refused_draft::{draft_line, save_refused_draft};
use hook_reply_rules::stop::digest;
use kit_store::block_triage::{strip_triage, triage_text};
use kit_store::dispatch::turn_text::{turn_of, TurnText};
use kit_store::exclusions::exclude_footer;
use kit_store::questions::question_brief::BRIEF_MIN_WORDS;
use kit_store::questions::question_summary_only::summary_only_problem;
use kit_store::questions::summary_drafts::{draft_summary, shown_note, summary_message, summary_shown_as_text};
use serde_json::{json, Map, Value};

pub const CHECK: &dyn Check = &QuestionGates;

const SUMMARY_KEPT_CHECK: &str = "question-summary-kept";
const SUMMARY_ONLY_CHECK: &str = "question-summary-only";
const SUMMARY_SLOT: &str = "<the whole plain summary Claude writes above the call: what is decided, what each option does and costs, the recommendation>";
const QUESTION_TRIAGE_WAITS: &str = "For a questionnaire refusal the triage goes in the first reply after the dialog, a message with no questionnaire; never above the resend (KIT-D204).";

/// One questionnaire call as the gates read it.
pub(crate) struct Asked<'a> {
    pub call: &'a Call,
    pub questions: &'a Value,
    pub root: String,
    pub transcript: String,
    /// The turn the call was made in, when the transcript can be read.
    pub turn: Option<TurnText>,
}

impl Asked<'_> {
    pub fn footer(&self, check_id: &str) -> String {
        exclude_footer(check_id, &self.transcript)
    }

    /// The repo has adopted the kit and excludes this check for no file.
    pub fn judges(&self, check_id: &str) -> bool {
        self.call.adopted() && !self.call.excluded(check_id, ".")
    }
}

/// A gate's refusal, its advisory context, or the error that skipped it.
#[derive(Default)]
pub(crate) struct Said {
    pub refusal: Option<String>,
    pub context: Option<String>,
}

pub(crate) fn refused(lines: Vec<String>) -> Said {
    Said { refusal: Some(lines.join("\n")), context: None }
}

type Gate = fn(&Asked) -> Result<Said, String>;

/// In the order their refusals are printed.
const GATES: [(&str, Gate); 11] = [
    ("question-gate", form::recommended),
    ("reask-gate", store::reask),
    ("ids-described-gate", store::ids_described),
    ("question-grounded-gate", store::grounded),
    ("question-brief-gate", form::ready),
    ("decision-gate", store::decision),
    ("question-wait-gate", form::wait),
    ("question-bundle-gate", form::bundle),
    ("speaker-names-gate", store::speaker),
    ("question-standalone-gate", form::standalone),
    ("quiet-hours-gate", form::quiet),
];

/// What the gates of a questionnaire say together.
#[derive(Default)]
pub struct Judged {
    /// Each refusing gate and its text, in the order they are printed.
    pub blocks: Vec<(&'static str, String)>,
    pub context: Vec<String>,
    /// Each gate that could not judge, and why.
    pub faults: Vec<(&'static str, String)>,
}

fn judged(asked: &Asked) -> Judged {
    let mut all = Judged::default();
    for (name, gate) in GATES {
        match gate(asked) {
            Ok(said) => {
                all.blocks.extend(said.refusal.map(|text| (name, text)));
                all.context.extend(said.context);
            }
            Err(error) => all.faults.push((name, error)),
        }
    }
    all
}

/// The questionnaire of a call, `None` when it holds no list of questions.
fn asked_by(call: &Call) -> Option<Asked<'_>> {
    let questions = call.payload.tool_input().get("questions").filter(|q| q.is_array())?;
    let turn = digest(call).and_then(|digest| turn_of(&digest, None, false));
    Some(Asked { call, questions, root: call.root(), transcript: call.transcript(), turn })
}

/// The verdict of the gates on a questionnaire, for a dry run of a draft: the kept summary is the caller's to judge.
pub fn judge(call: &Call) -> Judged {
    asked_by(call).map(|asked| judged(&asked)).unwrap_or_default()
}

/// The one text that refuses a questionnaire. `resend_line` names what to run before it is sent again.
pub fn consolidated(blocks: &[(&str, String)], resend_line: &str, transcript: &str) -> String {
    let body: Vec<String> = blocks.iter().map(|(gate, text)| format!("== {gate} ==\n{}", strip_triage(text).trim())).collect();
    [
        String::new(),
        format!("BLOCKED: this questionnaire fails {} check{}; every one is listed so a single rewrite passes them all.", blocks.len(), if blocks.len() == 1 { "" } else { "s" }),
        resend_line.to_string(),
        "A draft that passes with its \"summary\" is kept and shown to Chris above the dialog when the call is sent with the same questions; a call with no kept summary is refused (question-summary-kept).".to_string(),
        format!("Resending: repeat the WHOLE plain summary (at least {BRIEF_MIN_WORDS} words: what is decided, what each option does and costs, your recommendation) in the same message, directly above the call, and nothing else: no triage of this refusal, no note about it, no receipt (KIT-D204). A one-line note does not count, and the summary above the blocked call is not read for the resend (KIT-T1465)."),
        String::new(),
        body.join("\n\n"),
        String::new(),
        triage_text(transcript).to_string(),
        QUESTION_TRIAGE_WAITS.to_string(),
        String::new(),
    ]
    .join("\n")
}

pub struct QuestionGates;

impl Check for QuestionGates {
    fn name(&self) -> &'static str {
        "question-gates"
    }

    fn check_id(&self) -> &'static str {
        "orchestrate"
    }

    fn run(&self, call: &Call) -> Verdict {
        let Some(asked) = asked_by(call) else {
            return Ok(Answer::pass());
        };
        let questions = asked.questions;
        let Judged { mut blocks, mut context, faults } = judged(&asked);
        let mut answer = faults.into_iter().fold(Answer::pass(), |answer, (name, error)| answer.fault(name, error));
        let summary = draft_summary(questions, call.clock.now_ms, &call.env);
        let enabled = |check: &str| asked.root.is_empty() || !call.excluded(check, ".");
        let missing = if enabled(SUMMARY_KEPT_CHECK) { kept_summary_problem(questions, call.clock.now_ms, &call.env) } else { String::new() };
        if !missing.is_empty() {
            blocks.push((SUMMARY_KEPT_CHECK, format!("{missing}\n{}", asked.footer(SUMMARY_KEPT_CHECK))));
        }
        let off_topic = if enabled(SUMMARY_ONLY_CHECK) { summary_only_problem(&summary) } else { String::new() };
        if !off_topic.is_empty() {
            blocks.push((SUMMARY_ONLY_CHECK, format!("{off_topic}\n{}", asked.footer(SUMMARY_ONLY_CHECK))));
        }
        if !blocks.is_empty() {
            let shown = Some(summary.as_str()).filter(|s| !s.is_empty()).unwrap_or(SUMMARY_SLOT);
            let draft = json!({ "summary": shown, "questions": questions });
            let file = save_refused_draft("question", &draft, call.payload.tool_use_id(), call.clock.now_ms, &call.env);
            let text = consolidated(&blocks, &draft_line("question", &file), &asked.transcript);
            return Ok(Answer { refusal: Some(text), ..answer });
        }
        let prose: Vec<Value> = asked.turn.iter().flat_map(|turn| &turn.blocks).map(|b| Value::Object(Map::from_iter([("kind".to_string(), json!(b.kind)), ("text".to_string(), json!(b.text))]))).collect();
        if !summary.is_empty() && !summary_shown_as_text(&summary, &prose) {
            answer = answer.tell_user(summary_message(&summary));
            context.insert(0, shown_note(&summary));
        }
        if !context.is_empty() {
            answer = answer.context(context.join("\n\n"));
        }
        Ok(answer)
    }
}
