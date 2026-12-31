//! Runs live checks on a made-up event and sorts what they say.

use std::thread;
use std::time::{Duration, Instant};

use hook_core::{Call, Check, Payload, Verdict};
use kit_base::gate_dry_flag::GATE_DRY_RUN_ENV;
use kit_base::jstext;
use kit_store::block_triage::strip_triage;
use serde_json::Value;

use crate::{head, Dry};

/// No check of a dry run is left behind: the caller waits for the whole answer.
const CHECK_TIME: Duration = Duration::from_secs(60);
const NOTE_SHOWN_UNITS: usize = 700;

pub struct Said {
    pub gate: &'static str,
    pub text: String,
}

/// What the checks said: a refusal of the draft, or a word beside a pass.
#[derive(Default)]
pub struct Verdicts {
    pub blocks: Vec<Said>,
    pub notes: Vec<Said>,
}

/// The event `payload` in the folder `dir`, with `extra` variables over the caller's.
pub fn event(dry: &Dry, dir: &str, payload: Value, extra: &[(&str, &str)]) -> Result<Call, String> {
    let payload = Payload::from_value(payload).map_err(|why| why.to_string())?;
    let mut env = dry.env.for_event();
    // A git ended with the caller holds no index lock.
    for (name, value) in [(GATE_DRY_RUN_ENV, "1"), ("GIT_OPTIONAL_LOCKS", "0")].iter().chain(extra) {
        env.set(name, value);
    }
    Ok(Call { payload, env, clock: dry.clock, cwd: dir.to_string(), command_dir: String::new(), kit_root: dry.kit_root.clone(), deadline: Instant::now() + CHECK_TIME })
}

fn joined(parts: [&str; 2]) -> String {
    let kept: Vec<&str> = parts.into_iter().map(jstext::trim).filter(|text| !text.is_empty()).collect();
    kept.join("\n")
}

/// A check that failed would be skipped in the live session and filed there; here the reader is told it judged nothing.
fn unjudged(gate: &'static str, why: impl std::fmt::Display) -> Said {
    Said { gate, text: format!("judged NOTHING of this draft, it failed: {why}") }
}

fn sort(into: &mut Verdicts, gate: &'static str, verdict: Verdict) {
    let answer = match verdict {
        Ok(answer) => answer,
        Err(why) => return into.notes.push(unjudged(gate, why)),
    };
    into.notes.extend(answer.faults.iter().map(|fault| unjudged(gate, format!("{}: {}", fault.check, fault.message))));
    let beside = answer.notes + &answer.warnings;
    if let Some(refusal) = answer.refusal {
        return into.blocks.push(Said { gate, text: jstext::trim(&(beside + &refusal)).to_string() });
    }
    let text = joined([&beside, answer.context.as_deref().unwrap_or("")]);
    if !text.is_empty() {
        into.notes.push(Said { gate, text });
    }
}

/// The verdict of each check on the same event, in the order given.
pub fn verdicts(checks: &[&'static dyn Check], call: &Call) -> Verdicts {
    let mut all = Verdicts::default();
    thread::scope(|scope| {
        let running: Vec<_> = checks.iter().map(|check| (check.name(), scope.spawn(move || hook_core::judged(*check, call)))).collect();
        for (gate, thread) in running {
            match thread.join() {
                Ok(verdict) => sort(&mut all, gate, verdict),
                Err(_) => all.notes.push(unjudged(gate, "it crashed")),
            }
        }
    });
    all
}

/// The text without the triage rule: a draft has met no block.
fn cleaned(text: &str) -> String {
    jstext::trim(&strip_triage(text)).to_string()
}

/// A check that judges several things prints one BLOCKED line for each.
fn failures(blocks: &[Said]) -> usize {
    blocks.iter().map(|block| block.text.split('\n').filter(|line| line.starts_with("BLOCKED:")).count().max(1)).sum()
}

/// The one text that refuses a draft, `what` it is a draft of.
pub fn refusal(what: &str, blocks: &[Said]) -> String {
    let count = failures(blocks);
    let texts: Vec<String> = blocks.iter().map(|block| format!("== {} ==\n{}", block.gate, cleaned(&block.text))).collect();
    format!(
        "\nREFUSED: this {what} fails {count} check{}; every one is listed so a single rewrite passes them all.\nEach check is the live hook, run on the draft with what it remembers of this session; the run files, queues and remembers nothing.\n\n{}\n",
        if count == 1 { "" } else { "s" },
        texts.join("\n\n")
    )
}

/// The words beside a verdict, one line each.
pub fn warnings(notes: &[Said]) -> String {
    let line = |note: &Said| {
        let text = cleaned(&note.text);
        let shown = head(&text, NOTE_SHOWN_UNITS);
        let more = if shown.len() < text.len() { " ..." } else { "" };
        format!("WARN {}: {shown}{more}\n", note.gate)
    };
    notes.iter().map(line).collect()
}
