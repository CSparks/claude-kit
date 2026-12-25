//! What a session hears after its start: what a refreshed fact holds that the start did not print, a line for each fact.

use std::collections::HashSet;
use std::sync::LazyLock;

use hook_session_rules::live_sessions::ORIENT_WINDOW_MIN;
use kit_background_facts::{Kind, Known};
use regex::Regex;
use serde::de::DeserializeOwned;

use crate::live::Agent;
use crate::worktree::{porcelain_path, State};
use crate::{clip, Ctx};

const SHOWN: usize = 2;
const LINE_MAX: usize = 120;

/// An age in a line changes with every run and is no news.
static AGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+ ?(?:m|min|minutes?|h|hours?|d|days?)(?-u:\b)").expect("a fixed pattern"));

/// Has the session hear what `news` makes of the answer it was told, if any, and the next one.
pub fn follow<T: DeserializeOwned + Send + 'static>(
    ctx: &Ctx,
    kind: &Kind,
    repo: &str,
    told: Option<&Known>,
    news: impl FnOnce(Option<T>, T) -> Option<String> + Send + 'static,
) {
    let before = told.and_then(|known| serde_json::from_str(&known.value).ok());
    let say = move |known: &Known| serde_json::from_str(&known.value).ok().and_then(|now| news(before, now)).into_iter().collect();
    ctx.facts.follow([ctx.call.payload.session_id(), repo], kind, &ctx.call.env, ctx.call.clock.now_ms, told, say);
}

/// "a; b; +3 more".
fn first_of(all: &[&str]) -> String {
    let more = all.len().saturating_sub(SHOWN);
    let shown = all.iter().take(SHOWN).map(|line| clip(line.trim(), LINE_MAX));
    shown.chain((more > 0).then(|| format!("+{more} more"))).collect::<Vec<_>>().join("; ")
}

/// The lines of a list that were not in it before.
pub fn new_lines(title: &str, told: Option<Vec<String>>, now: Vec<String>) -> Option<String> {
    let bare = |line: &str| AGE.replace_all(line, "").into_owned();
    let told: HashSet<String> = told.iter().flatten().map(|line| bare(line)).collect();
    let new: Vec<&str> = now.iter().map(String::as_str).filter(|line| !line.trim().is_empty() && !told.contains(&bare(line))).collect();
    (!new.is_empty()).then(|| format!("{title}: {}", first_of(&new)))
}

/// Commits, uncommitted files and the distance from origin.
pub fn new_state(label: &str, told: Option<State>, now: State) -> Option<String> {
    if !now.barred.is_empty() {
        return new_lines(label, told.map(|told| told.barred), now.barred);
    }
    let was_told = told.is_some();
    let told = told.unwrap_or_default();
    let sha = |line: &str| line.split(' ').next().unwrap_or("").to_string();
    let known: HashSet<String> = told.recent.lines().map(sha).collect();
    let commits: Vec<&str> = now.recent.lines().filter(|line| !line.is_empty() && !known.contains(&sha(line))).collect();
    let mut parts = Vec::new();
    if !commits.is_empty() {
        let fresh = commits.iter().filter(|line| now.fresh.iter().any(|commit| commit.sha == sha(line))).count();
        let live = if fresh > 0 { format!(" ({fresh} in the last {ORIENT_WINDOW_MIN} min; if not yours, another session is live here)") } else { String::new() };
        parts.push(format!("commits {}{live}", first_of(&commits)));
    }
    if now.distance != told.distance {
        match now.distance {
            Some((ahead, behind)) if ahead > 0 && behind > 0 => {
                parts.push(format!("DIVERGED FROM ORIGIN, ahead {ahead} / behind {behind}: fetch + rebase BEFORE working"));
            }
            Some((_, behind)) if behind > 0 => parts.push(format!("behind origin by {behind}")),
            _ if told.distance.is_some_and(|(_, behind)| behind > 0) => parts.push("no longer behind origin".to_string()),
            _ => {}
        }
    }
    let files: HashSet<String> = told.dirty.iter().map(|line| porcelain_path(line)).collect();
    let dirty: Vec<String> = now.dirty.iter().map(|line| porcelain_path(line)).filter(|path| !path.is_empty() && !files.contains(path)).collect();
    if !dirty.is_empty() {
        parts.push(format!("uncommitted {}", first_of(&dirty.iter().map(String::as_str).collect::<Vec<_>>())));
    } else if was_told && !told.dirty.is_empty() && now.dirty.is_empty() {
        parts.push("nothing uncommitted any more".to_string());
    }
    (!parts.is_empty()).then(|| format!("{label}: {}", parts.join("; ")))
}

/// The agents of the project `slug` that were not listed, or how many the machine has when none was.
pub fn new_agents(slug: &str, told: Option<Vec<Agent>>, now: Vec<Agent>) -> Option<String> {
    let known: HashSet<&str> = told.iter().flatten().map(|agent| agent.id.as_str()).collect();
    let own: Vec<String> = now
        .iter()
        .filter(|agent| agent.project == slug && !known.contains(agent.id.as_str()))
        .map(|agent| format!("{} {}", agent.kind, agent.description))
        .collect();
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    match (own.is_empty(), told.is_none() && !now.is_empty()) {
        (false, _) => Some(format!("LIVE agents in this project: {}", first_of(&own))),
        (true, true) => Some(format!("LIVE agents: {} on this machine, none in this project", now.len())),
        (true, false) => None,
    }
}
