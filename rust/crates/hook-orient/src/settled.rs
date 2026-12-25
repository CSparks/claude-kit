//! What is already settled (lib/orient/decisions.mjs): the foundational decisions, always, and the standing ones that
//! bear on the files being changed.

use std::collections::BTreeSet;

use kit_store::cache::Front;
use kit_store::exclusions::glob_to_regexp;

use crate::decision_facts::{decisions, is_set, replacements, title};
use crate::{clip, Ctx};

const TITLE_CLIP: usize = 120;
const IDENTITY_CLIP: usize = 140;

fn line(decision: &Front, max: usize) -> String {
    format!("  {} — {}", decision.id, clip(title(decision), max))
}

/// What the project is, whatever is being worked on.
pub fn identity(ctx: &mut Ctx) {
    let all = decisions(&ctx.call.env, &ctx.root);
    let found: Vec<&Front> = all.iter().flatten().filter(|d| is_set(d, "standing") && is_set(d, "foundational")).collect();
    if found.is_empty() {
        return;
    }
    ctx.out.push("--- PROJECT IDENTITY (foundational — ALWAYS true; this is what the project IS; cite, never contradict) ---".into());
    ctx.out.extend(found.iter().map(|d| line(d, IDENTITY_CLIP)));
    ctx.out.push(String::new());
    ctx.shown_decisions.extend(found.iter().map(|d| d.id.clone()));
}

/// True for a decision that names no scope, or one the changed paths or the recent commits touch.
fn in_scope(decision: &Front, signals: &str, changed: &[String]) -> bool {
    let (scope, globs) = (decision.field("scope"), decision.list("paths"));
    if scope.is_empty() && globs.is_empty() {
        return true;
    }
    (!scope.is_empty() && signals.contains(&scope.to_lowercase()))
        || globs.iter().filter_map(|glob| glob_to_regexp(glob)).any(|glob| changed.iter().any(|path| glob.is_match(path)))
}

pub fn standing(ctx: &mut Ctx) {
    let all = decisions(&ctx.call.env, &ctx.root);
    let Ok(all) = all.as_ref() else { return };
    let gone = replacements(all);
    let signals = format!("{} {}", ctx.changed.join(" "), ctx.recent_commits).to_lowercase();
    let (shown, deferred): (Vec<&Front>, Vec<&Front>) = all
        .iter()
        .filter(|d| is_set(d, "standing") && !is_set(d, "foundational") && !gone.contains_key(&d.id))
        .partition(|d| in_scope(d, &signals, &ctx.changed));
    if shown.is_empty() && deferred.is_empty() {
        return;
    }
    let mut lines: Vec<String> = shown.iter().map(|d| line(d, TITLE_CLIP)).collect();
    if !deferred.is_empty() {
        let scopes: BTreeSet<&str> = deferred.iter().map(|d| d.field("scope")).filter(|scope| !scope.is_empty()).collect();
        let scopes = match scopes.len() {
            0 => String::new(),
            _ => format!(" (scopes: {})", scopes.into_iter().collect::<Vec<_>>().join(", ")),
        };
        let judged = if ctx.git_unread.is_empty() {
            "out of scope".to_string()
        } else {
            format!("not found in scope, the git state of {} not being read yet", ctx.git_unread.join(", "))
        };
        lines.push(format!("  +{} more standing decision(s) {judged}{scopes} — check before deciding in those areas (q fts <area>).", deferred.len()));
    }
    ctx.shown_decisions.extend(shown.iter().map(|d| d.id.clone()));
    ctx.block("--- STANDING decisions in scope (settled — CITE, never re-ask or relitigate) ---", lines);
}
