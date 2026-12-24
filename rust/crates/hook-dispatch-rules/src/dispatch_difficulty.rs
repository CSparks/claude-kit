//! The `dispatch-difficulty` check of the dispatch gate (hooks/dispatch-difficulty.mjs).

use std::fs::File;
use std::io::{self, Read};

use kit_base::jstext;
use kit_base::Env;
use kit_store::difficulty::{family_of_tier, parse_difficulty, split_reason, Difficulty, EXAMPLE_TAG, RUBRIC_LINES};
use kit_store::dispatch::dispatch_job::model_override;
use kit_store::dispatch::dispatch_outcomes::family_of;
use kit_store::tickets::js_text::date_parse;
use serde_json::Value;

use crate::context::Dispatch;
use crate::js::{re, text};

pub const DIFFICULTY_CHECK: &str = "dispatch-difficulty";
const DEFAULT_SINCE: &str = "2026-11-19T01:30:00Z";
const HEAD_BYTES: u64 = 64 * 1024;

/// Sessions whose transcript starts before this instant are warned only; `None` for an unreadable override.
pub fn enforced_since(env: &Env) -> Option<i64> {
    date_parse(env.non_empty("CLAUDE_KIT_DIFFICULTY_SINCE").unwrap_or(DEFAULT_SINCE))
}

/// The first timestamp of the session transcript, read from its head only.
fn session_start_ms(transcript: &str) -> Option<i64> {
    let mut head = Vec::new();
    File::open(transcript).ok()?.take(HEAD_BYTES).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let stamp = re!(r#""timestamp"\s*:\s*"([^"]+)""#).captures(&head)?;
    date_parse(&stamp[1])
}

fn fallback_line(call: &Dispatch) -> io::Result<String> {
    let job = call.job();
    let ladder = call.ladder()?;
    let family = ladder.jobs.get(&job).map(|row| row.get("family").and_then(Value::as_str).unwrap_or("undefined"));
    Ok(family.map_or_else(String::new, |f| format!("  Without an assessment the agent definition's default would have given job {job} -> {f}: a fallback suggestion only (KIT-D170).")))
}

fn problem_of(call: &Dispatch) -> (String, Option<Difficulty>) {
    let Some(assessment) = parse_difficulty(call.prompt).or_else(|| parse_difficulty(call.description())) else {
        return ("this delegation carries no difficulty assessment".to_string(), None);
    };
    if !assessment.problems.is_empty() {
        let why = format!("its difficulty tag does not hold together: {}", assessment.problems.join("; "));
        return (why, Some(assessment));
    }
    let split = split_reason(Some(&assessment), call.prompt);
    if !split.is_empty() {
        return (format!("the brief must be split into one dispatch per concern: {split}"), Some(assessment));
    }
    let model = jstext::trim(text(call.input, "model"));
    if !model.is_empty() && family_of(model) != assessment.family && model_override(call.prompt).is_empty() {
        let why = format!("model \"{model}\" is not the family its {} assessment gives ({})", assessment.tier, assessment.family);
        return (why, Some(assessment));
    }
    (String::new(), Some(assessment))
}

/// Either field may be empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DifficultyVerdict {
    pub block: String,
    pub warn: String,
}

/// An error means the capability table cannot be read; the dispatch is then refused.
pub fn difficulty_check(call: &Dispatch, transcript: &str, footer: &str, now_ms: i64) -> io::Result<DifficultyVerdict> {
    let (why, assessment) = problem_of(call);
    if why.is_empty() {
        return Ok(DifficultyVerdict::default());
    }
    let tier_line = assessment
        .filter(|a| !a.implied_tier.is_empty())
        .map(|a| format!("  The scores sum to {}: {} -> {}.", a.sum, a.implied_tier, family_of_tier(&a.implied_tier)))
        .unwrap_or_default();
    let mut lines = vec![
        format!("{why} (KIT-T1414, KIT-D170): the family of a dispatch follows the assessed difficulty of the job, never the agent definition."),
        tier_line,
        fallback_line(call)?,
        String::new(),
    ];
    lines.extend(RUBRIC_LINES.iter().map(|l| l.to_string()));
    lines.extend([
        String::new(),
        format!("Ready to paste into the prompt (adjust each field to this job): {EXAMPLE_TAG}"),
        "A deliberate exception to the family: add [model-override: <reason>].".to_string(),
    ]);
    lines.retain(|l| !l.is_empty());
    let text = lines.join("\n");
    let started = (!transcript.is_empty()).then(|| session_start_ms(transcript)).flatten();
    let enforced = enforced_since(call.env).is_some_and(|since| started.is_some_and(|at| at >= since) && now_ms >= since);
    Ok(if enforced {
        DifficultyVerdict { block: format!("BLOCKED: {text}\n\n{footer}"), warn: String::new() }
    } else {
        DifficultyVerdict { block: String::new(), warn: format!("NOTE (not enforced in this session; it starts refusing after a restart): {text}") }
    })
}
