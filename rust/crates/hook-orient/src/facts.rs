//! The slow sections, worked out off the start's path: earlier uncommitted work (lib/orient/prior-work.mjs), framework
//! checkouts with work of their own (lib/orient/framework-drift.mjs, lib/framework-drift/census.mjs), and what ended
//! agents and shells left behind (lib/orient/agents.mjs). Each prints its last answer with that answer's age.

use std::collections::HashSet;

use hook_session_rules::framework_drift::discover::framework_checkouts;
use hook_session_rules::framework_drift::safe_git::verified_git_dir;
use kit_base::jspath::{self, Style};
use hook_session_rules::framework_drift::state::{read_drift, Drift};
use hook_session_rules::prior_work::{prior_work as find_prior_work, prior_work_lines, Query};
use hook_session_rules::Host;
use kit_background_facts::{line, Kind, Run};
use kit_broker::builds::health_read::health_warnings;
use kit_broker::builds::summary::{broker_lines, no_daemon_block};
use kit_store::frameworks::frameworks::load_frameworks;
use kit_store::registry::{read_registry, registry_path};
use serde::{Deserialize, Serialize};

use crate::{later, Ctx};

const EARLIER_WORK: &str = "EARLIER UNCOMMITTED WORK";
const FRAMEWORKS: &str = "FRAMEWORK DRIFT";
const PRIOR: Kind = Kind { name: "orient-prior-work", stale_after_ms: 10 * 60_000, limit_ms: 60_000 };
const DRIFT: Kind = Kind { name: "orient-framework-drift", stale_after_ms: 5 * 60_000, limit_ms: 90_000 };
const BROKER: Kind = Kind { name: "orient-broker", stale_after_ms: 60_000, limit_ms: 30_000 };
const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
const SHOWN_CHECKOUTS: usize = 8;
const PRIOR_SHOWN: usize = 12;

/// The lines of a fact and when they were taken; `None` while the first run is going. The session hears later, under
/// `title`, what a newer answer adds.
pub fn lines_of(
    ctx: &Ctx,
    kind: &Kind,
    repo: &str,
    title: &'static str,
    work: impl FnOnce(&Run) -> Option<Vec<String>> + Send + 'static,
) -> Option<(Vec<String>, String)> {
    let now = ctx.call.clock.now_ms;
    let known = ctx.facts.ask(kind, repo, &ctx.call.env, now, move |run| serde_json::to_string(&work(run)?).ok());
    later::follow(ctx, kind, repo, known.as_ref(), move |told, now| later::new_lines(title, told, now));
    let known = known?;
    Some((serde_json::from_str(&known.value).ok()?, known.checked(now)))
}

pub fn pending(what: &str) -> String {
    let why = if line::is_open() { "yet (a check is under way; a later event of this session says what it finds)" } else { "(no hook service runs, so nothing checks it)" };
    format!("--- {what}: not checked {why} ---")
}

pub fn prior_work(ctx: &mut Ctx) {
    let kit_root = ctx.call.kit_root.clone();
    let found = lines_of(ctx, &PRIOR, &ctx.root, EARLIER_WORK, move |run| {
        // The working-tree section names what is not read.
        if !barred(run, &kit_root).is_empty() {
            return Some(Vec::new());
        }
        let found = find_prior_work(&run.repo, &Query { paths: &[], min_age_ms: DAY_MS, now_ms: run.now_ms }, &run.env);
        if found.untracked.is_empty() && found.stashes.is_empty() {
            return Some(Vec::new());
        }
        Some(prior_work_lines(&found, PRIOR_SHOWN))
    });
    match found {
        None => ctx.out.push(pending(EARLIER_WORK)),
        Some((lines, checked)) if !lines.is_empty() => {
            ctx.block(&format!("--- {EARLIER_WORK} (older than a day; {checked}) ---"), lines);
            ctx.out.push("  Read each before building beside it: use it, merge it, or report it. Never build the same rule again.".into());
        }
        Some(_) => {}
    }
}

/// The broker's side: finding its home asks git.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Broker {
    pub health: Vec<String>,
    pub no_daemon: Vec<String>,
    pub status: Vec<String>,
}

pub fn broker(ctx: &Ctx) -> Option<(Broker, String)> {
    let (kit_root, now) = (ctx.call.kit_root.clone(), ctx.call.clock.now_ms);
    let known = ctx.facts.ask(&BROKER, &ctx.root, &ctx.call.env, now, move |run| {
        if !barred(run, &kit_root).is_empty() {
            return serde_json::to_string(&Broker::default()).ok();
        }
        let found = Broker {
            health: health_warnings(&run.repo, &run.env),
            no_daemon: no_daemon_block(&run.repo, &kit_root, run.now_ms, &run.env).unwrap_or_default(),
            status: broker_lines(&run.repo, run.now_ms, &run.env).unwrap_or_default(),
        };
        serde_json::to_string(&found).ok()
    });
    let all = |found: Broker| [found.health, found.no_daemon, found.status].concat();
    later::follow(ctx, &BROKER, &ctx.root, known.as_ref(), move |told, now| later::new_lines("BUILD BROKER", told.map(all), all(now)));
    let known = known?;
    Some((serde_json::from_str(&known.value).ok()?, known.checked(now)))
}

fn plural(count: usize, word: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { word } else { many })
}

fn holdings(drift: &Drift) -> String {
    [
        (drift.tracked_edits.len(), "tracked edit", "tracked edits", ""),
        (drift.untracked.len(), "untracked file", "untracked files", ""),
        (drift.local_commits.len(), "local commit", "local commits", " not on origin/main"),
        (drift.stashes.len(), "stash", "stashes", ""),
    ]
    .iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many, after)| format!("{}{after}", plural(*count, one, many)))
    .collect::<Vec<_>>()
    .join(", ")
}

fn age_text(ms: f64) -> String {
    let minutes = (ms / 60_000.0).round().max(0.0) as usize;
    let text = |count: usize, unit: &str| format!("{} ago", plural(count, unit, &format!("{unit}s")));
    if minutes < 60 {
        return text(minutes, "minute");
    }
    let hours = (minutes as f64 / 60.0).round() as usize;
    if hours < 24 {
        text(hours, "hour")
    } else {
        text((hours as f64 / 24.0).round() as usize, "day")
    }
}

/// What one census found.
#[derive(Default)]
pub struct Census {
    pub drifted: Vec<(Drift, String)>,
    pub unread: usize,
    pub unverified: Vec<String>,
    pub unregistered: Vec<String>,
}

pub fn drift_lines(census: &Census, now: i64) -> Vec<String> {
    let slashed = |path: &str| path.replace('\\', "/");
    let named = |paths: &[String]| paths.iter().take(SHOWN_CHECKOUTS).map(|p| slashed(p)).collect::<Vec<_>>().join(", ");
    let mut lines = Vec::new();
    let found = census.drifted.len();
    if found > 0 {
        lines.push(format!(
            "{} on this machine hold work origin/main lacks; reconcile each onto the framework's main, never set it aside:",
            plural(found, "framework checkout", "framework checkouts")
        ));
        lines.extend(census.drifted.iter().take(SHOWN_CHECKOUTS).map(|(d, framework)| {
            let oldest = d.since_ms.map_or_else(String::new, |since| format!("; oldest {}", age_text(now as f64 - since)));
            format!("  {} ({framework}): {}{oldest}", slashed(&d.path), holdings(d))
        }));
        if found > SHOWN_CHECKOUTS {
            lines.push(format!("  +{} more", found - SHOWN_CHECKOUTS));
        }
    }
    if census.unread > 0 {
        lines.push(format!("  {} not read (time budget or a git failure)", plural(census.unread, "checkout", "checkouts")));
    }
    if !census.unregistered.is_empty() {
        lines.push(format!(
            "  {} named like the framework not read (not a registered project's own folder or real submodule; register the project to read it): {}",
            plural(census.unregistered.len(), "folder", "folders"),
            named(&census.unregistered)
        ));
    }
    if !census.unverified.is_empty() {
        lines.push(format!(
            "  {} unverified, not read (its git config holds a key git could run a program from, or its .git is not a directory or a pointer inside its parent): {}",
            plural(census.unverified.len(), "registered checkout", "registered checkouts"),
            named(&census.unverified)
        ));
    }
    lines
}

fn checkout_key(path: &str) -> String {
    jspath::realpath(path).unwrap_or_else(|| path.to_string()).replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Every background run asks this before any git in `repo`: the framework checkouts at or inside it that are not read,
/// as the lines the census prints for them. Empty when git may run.
pub fn barred(run: &Run, kit_root: &str) -> Vec<String> {
    let frameworks = load_frameworks(&format!("{kit_root}/frameworks"));
    let registry = read_registry(&registry_path(&run.env));
    let known = framework_checkouts(&frameworks, &registry, &run.env);
    let repo = checkout_key(&run.repo);
    let mut found: Vec<String> = frameworks
        .iter()
        .filter_map(|f| f.submodule.as_deref().filter(|name| !name.is_empty()))
        .flat_map(|name| {
            let itself = jspath::basename(Style::native(), &run.repo) == name;
            [itself.then(|| run.repo.clone()), Some(jspath::join(Style::native(), &[&run.repo, name]))]
        })
        .flatten()
        .filter(|path| std::path::Path::new(path).join(".git").exists())
        .collect();
    let inside = |path: &str| checkout_key(path) == repo || checkout_key(path).starts_with(&format!("{repo}/"));
    found.extend(known.iter().filter(|c| inside(&c.path)).map(|c| c.path.clone()));
    let mut seen = HashSet::new();
    let mut census = Census::default();
    for path in found.into_iter().filter(|path| seen.insert(checkout_key(path))) {
        if !verified_git_dir(&path) {
            census.unverified.push(path);
        } else if known.iter().any(|c| !c.registered && checkout_key(&c.path) == checkout_key(&path)) {
            census.unregistered.push(path);
        }
    }
    drift_lines(&census, 0)
}

fn census(run: &Run, kit_root: &str) -> Census {
    let frameworks = load_frameworks(&format!("{kit_root}/frameworks"));
    let registry = read_registry(&registry_path(&run.env));
    let mut census = Census::default();
    for checkout in framework_checkouts(&frameworks, &registry, &run.env) {
        if !checkout.registered {
            census.unregistered.push(checkout.path);
        } else if run.left_ms() == 0 {
            census.unread += 1;
        } else {
            let drift = read_drift(&checkout.path, Host { env: &run.env, kit_root });
            if drift.unverified {
                census.unverified.push(checkout.path);
            } else if drift.drifted {
                census.drifted.push((drift, checkout.framework));
            } else if drift.unread {
                census.unread += 1;
            }
        }
    }
    census
}

pub fn framework_drift(ctx: &mut Ctx) {
    let kit_root = ctx.call.kit_root.clone();
    let found = lines_of(ctx, &DRIFT, "", FRAMEWORKS, move |run| Some(drift_lines(&census(run, &kit_root), run.now_ms)));
    match found {
        None => ctx.out.push(pending(FRAMEWORKS)),
        Some((lines, checked)) if !lines.is_empty() => ctx.block(&format!("--- {FRAMEWORKS} ({checked}) ---"), lines),
        Some(_) => {}
    }
}
