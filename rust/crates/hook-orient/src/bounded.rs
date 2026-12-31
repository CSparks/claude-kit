//! The sections of a start, read on a thread of their own. A disk that answers slowly holds up the database and every file
//! alike, so the start waits for them only so long: the ones not in by then are those of an earlier start, with its age, and
//! the session hears from a later event what the slow ones add.

use std::panic::resume_unwind;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use hook_core::Call;
use kit_background_facts::{line, pending, unsaid, Facts, Kind, Known};

use crate::budget::{fit, ORIENT_BUDGET_BYTES};
use crate::{Ctx, SECTIONS};

/// Every start reads all of it again.
const START: Kind = Kind { name: "orient-sections", stale_after_ms: 0, limit_ms: 60_000 };
const REST: &str = "THE REST OF THE ORIENTATION (tickets, decisions, working tree, agents)";

type Fault = (&'static str, String);

/// What one section said: its lines, and those for the top of the text.
struct Part {
    top: Vec<String>,
    lines: Vec<String>,
    faults: Vec<Fault>,
}

/// The lines of each section by its name.
type Kept = Vec<(String, Vec<String>)>;

/// Reads every section in order. The start may have gone on without the last ones, so nobody need listen.
fn read(call: &Call, facts: &'static Facts, parts: &Sender<Part>) -> Kept {
    let mut ctx = Ctx::new(call, facts);
    let mut kept = Kept::new();
    for (name, section) in SECTIONS {
        call.env.timed(name, || section(&mut ctx));
        let part = Part { top: std::mem::take(&mut ctx.top), lines: std::mem::take(&mut ctx.out), faults: std::mem::take(&mut ctx.faults) };
        kept.push((name.to_string(), [part.top.as_slice(), &part.lines].concat()));
        let _ = parts.send(part);
    }
    kept
}

/// The lines an answer holds of the sections from `from` on.
fn rest_of(known: &Known, from: usize) -> Vec<String> {
    let kept: Kept = serde_json::from_str(&known.value).unwrap_or_default();
    let late = |name: &String| SECTIONS[from..].iter().any(|(section, _)| section == name);
    kept.into_iter().filter(|(name, _)| late(name)).flat_map(|(_, lines)| lines).collect()
}

/// What `now` holds that was not told, within the size of a start.
fn news(told: &[String], now: &[String]) -> Vec<String> {
    let new = unsaid(told, now);
    if new.is_empty() {
        return new;
    }
    let text = format!("--- What the slow part of this session's start has to add ---\n{}", new.join("\n"));
    vec![fit(&text, ORIENT_BUDGET_BYTES, "").0]
}

/// Fills `ctx` with the sections that are in after `wait`, and an earlier start's in place of the others.
pub fn sections(ctx: &mut Ctx, facts: &'static Facts, wait: Duration) {
    let (call, started) = (ctx.call.clone(), Instant::now());
    let ((parts, arriving), (all, whole)) = (channel(), channel());
    let reader = std::thread::Builder::new().name("orientation".into()).spawn(move || {
        let kept = read(&call, facts, &parts);
        let _ = all.send(serde_json::to_string(&kept).unwrap_or_default());
    });
    let (env, now) = (&ctx.call.env, ctx.call.clock.now_ms);
    let known = facts.ask(&START, &ctx.root, env, now, move |run| whole.recv_timeout(Duration::from_millis(run.left_ms())).ok());
    let mut read = 0;
    while read < SECTIONS.len() {
        match arriving.recv_timeout(wait.saturating_sub(started.elapsed())) {
            Ok(Part { top, lines, faults }) => {
                read += 1;
                ctx.top.extend(top);
                ctx.out.extend(lines);
                ctx.faults.extend(faults);
            }
            Err(RecvTimeoutError::Timeout) => break,
            Err(RecvTimeoutError::Disconnected) => {
                // Its fault is the check's.
                if let Some(Err(panic)) = reader.ok().map(|reader| reader.join()) {
                    resume_unwind(panic);
                }
                break;
            }
        }
    }
    let at = ctx.out.len().min(1);
    ctx.out.splice(at..at, std::mem::take(&mut ctx.top));
    if read == SECTIONS.len() {
        return;
    }
    let told = known.as_ref().map(|known| rest_of(known, read)).unwrap_or_default();
    match &known {
        None => ctx.out.push(pending(REST)),
        Some(known) => {
            let later = if line::is_open() { "; a later event of this session says what is new" } else { "" };
            ctx.block(&format!("--- FROM AN EARLIER START ({}), as the disk answers slowly now{later} ---", known.checked(now)), told.iter().cloned());
        }
    }
    facts.follow([ctx.call.payload.session_id(), &ctx.root], &START, env, now, known.as_ref(), move |known| news(&told, &rest_of(known, read)));
}
