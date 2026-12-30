//! Commits and working-tree temperature (lib/orient/worktree.mjs). Each repo's git state is one background fact: the
//! fetch, the log, the status and the distance from origin, printed with its age.

use std::path::Path;

use hook_session_rules::live_sessions::{recent_commits, ORIENT_WINDOW_MIN};
use kit_background_facts::{Kind, Run};
use kit_base::jspath::{self, Style};
use kit_base::paths::{central_data_root, project_name};
use kit_base::exec::git;
use kit_store::config::watch_repos;
use kit_store::git_state::{ahead_behind, fetch_failed, fetch_repos, format_wip, wip_summary, Wip};
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::registry::{read_registry, record_project, registry_path, Record};
use serde::{Deserialize, Serialize};

use crate::facts::{barred, pending};
use crate::{clip, later, locks, memory, Ctx};

const REPO: Kind = Kind { name: "orient-repo", stale_after_ms: 60_000, limit_ms: 60_000 };
const COMMITS: &str = "-6";
const LINE_MAX: usize = 120;
const FRESH_SUBJECT_MAX: usize = 80;
const WIP_FILES_SHOWN: usize = 8;
const WIP_COMMITS_SHOWN: usize = 5;
const MS_PER_MIN: i64 = 60_000;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fresh {
    pub sha: String,
    pub at_ms: i64,
    pub author: String,
    pub subject: String,
}

/// One repo's git state.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub recent: String,
    pub fresh: Vec<Fresh>,
    pub dirty: Vec<String>,
    pub unpushed: Vec<String>,
    /// Ahead and behind, when there is an upstream.
    pub distance: Option<(u64, u64)>,
    pub last_commit_s: Option<i64>,
    /// The latest fetch failed, so the distance is from an earlier one.
    #[serde(default)]
    pub fetch_failed: bool,
    /// Why no git ran here or why it did not tell; every other field is then empty.
    #[serde(default)]
    pub barred: Vec<String>,
}

fn read_state(run: &Run, kit_root: &str) -> Option<State> {
    let (repo, env, now) = (run.repo.as_str(), &run.env, run.now_ms);
    let barred = barred(run, kit_root);
    if !barred.is_empty() {
        return Some(State { barred, ..State::default() });
    }
    fetch_repos(std::slice::from_ref(&run.repo), now, run.left_ms(), env, kit_root);
    let wip = wip_summary(repo, env);
    if let Some(why) = wip.unread {
        return Some(State { barred: vec![format!("  not checked: {why}")], ..State::default() });
    }
    let fresh = recent_commits(repo, ORIENT_WINDOW_MIN, now, env).unwrap_or_default();
    Some(State {
        recent: git(&["-C", repo, "log", "--oneline", COMMITS], repo, env),
        fresh: fresh.into_iter().map(|c| Fresh { sha: c.sha, at_ms: now - c.minutes * MS_PER_MIN, author: c.author, subject: c.subject }).collect(),
        dirty: wip.dirty,
        unpushed: wip.unpushed,
        distance: ahead_behind(repo, env).map(|d| (d.ahead, d.behind)),
        fetch_failed: fetch_failed(repo, env, kit_root),
        last_commit_s: git(&["-C", repo, "log", "-1", "--format=%ct"], repo, env).trim().parse().ok(),
        barred: Vec::new(),
    })
}

fn state_of(ctx: &Ctx, repo: &str, label: &str) -> Option<(State, String)> {
    let (kit_root, now) = (ctx.call.kit_root.clone(), ctx.call.clock.now_ms);
    let known = ctx.facts.ask(&REPO, repo, &ctx.call.env, now, move |run| serde_json::to_string(&read_state(run, &kit_root)?).ok());
    let label = label.to_string();
    later::follow(ctx, &REPO, repo, known.as_ref(), move |told, now| later::new_state(&label, told, now));
    let known = known?;
    Some((serde_json::from_str(&known.value).ok()?, known.checked(now)))
}

fn recent(ctx: &mut Ctx, found: &Option<(State, String)>) {
    let Some((state, checked)) = found else {
        ctx.out.push(pending("Recent commits"));
        return;
    };
    ctx.out.push(format!("--- Recent commits ({checked}) ---"));
    if !state.barred.is_empty() {
        ctx.out.push("  not read; see Working tree".into());
        return;
    }
    ctx.out.push(state.recent.trim().split('\n').map(|l| clip(l, LINE_MAX)).collect::<Vec<_>>().join("\n"));
    // Several live sessions in the claude-kit checkout are normal (KIT-D155).
    let now = ctx.call.clock.now_ms;
    let window_ms = ORIENT_WINDOW_MIN as i64 * MS_PER_MIN;
    let fresh: Vec<&Fresh> = state.fresh.iter().filter(|c| now - c.at_ms <= window_ms).collect();
    if fresh.is_empty() || is_kit_checkout(Path::new(&ctx.root)) {
        return;
    }
    let mut lines: Vec<String> = fresh
        .iter()
        .map(|c| format!("  {} {}m ago ({}) {}", c.sha, (now - c.at_ms) / MS_PER_MIN, c.author, clip(&c.subject, FRESH_SUBJECT_MAX)))
        .collect();
    lines.push("  If you did not make these, coordinate before editing shared files (one checkout, on main — KIT-D039).".into());
    ctx.block(&format!("!! FRESH COMMITS (last {ORIENT_WINDOW_MIN} min) — MAY BE ANOTHER LIVE SESSION in this repo:"), lines);
}

/// Records the project, and says when its notebook lies in the repo though a central store is registered.
fn centralization(ctx: &Ctx, data_root: Option<&str>) -> Option<String> {
    let env = &ctx.call.env;
    let registry = registry_path(env);
    // With no home folder the registry's path is relative: writing it would leave a file wherever the service runs.
    if !Path::new(&registry).is_absolute() {
        return Some(format!("!! PROJECT NOT RECORDED: no home folder is set, so the machine registry ({registry}) has no place; nothing was written."));
    }
    let name = project_name(&ctx.root);
    let set_command = jspath::join(Style::native(), &[&ctx.call.kit_root, "scripts", "registry-set.mjs"]);
    record_project(&Record { registry: &registry, name: &name, repo_root: &ctx.root, data_root, set_command: &set_command }, env);
    let central = read_registry(&registry).data_root()?.to_string();
    let root = Path::new(&ctx.root);
    let in_repo = data_root.is_none() && root.join(".ai").exists() && !is_kit_checkout(root);
    in_repo.then(|| {
        format!("!! NOTEBOOK IN-REPO, NOT CENTRALIZED: a central store is registered ({central}) but this project's .ai lives in-repo — invisible on other machines. Centralize it: node <kit>/scripts/reconcile-central.mjs (dry-run) then --execute {name}.")
    })
}

/// The path of a `git status --porcelain` line, the new one of a rename.
pub fn porcelain_path(line: &str) -> String {
    let path = line.trim_start().split_once(char::is_whitespace).filter(|(state, _)| state.len() <= 2).map_or(line, |(_, path)| path).trim();
    let path = path.split(" -> ").nth(1).unwrap_or(path);
    let path = path.strip_prefix(['"', '\'']).unwrap_or(path);
    path.strip_suffix(['"', '\'']).unwrap_or(path).to_string()
}

pub fn section(ctx: &mut Ctx) {
    let style = Style::native();
    let base = |path: &str| jspath::basename(style, path).to_string();
    let own_label = format!("project ({})", base(&ctx.root));
    let project = state_of(ctx, &ctx.root, &own_label);
    ctx.last_commit_s = project.as_ref().and_then(|(state, _)| state.last_commit_s);
    ctx.recent_commits = project.as_ref().map(|(state, _)| state.recent.clone()).unwrap_or_default();
    recent(ctx, &project);

    let data_root = central_data_root(&ctx.root, &ctx.call.env);
    let banner = centralization(ctx, data_root.as_deref());
    let mut repos = vec![(ctx.root.clone(), own_label)];
    repos.extend(data_root.map(|root| (root, "data repo (.ai)".to_string())));
    for rel in watch_repos(&ctx.root) {
        let abs = jspath::resolve(style, &ctx.root, &[&rel]);
        if std::path::Path::new(&abs).exists() {
            let label = format!("watched: {}", base(&abs));
            repos.push((abs, label));
        }
    }

    ctx.block("--- Working tree (uncommitted + unpushed) ---", []);
    let mut diverged = Vec::new();
    let mut project = project;
    for (repo, label) in &repos {
        let found = if *repo == ctx.root { project.take() } else { state_of(ctx, repo, label) };
        let Some((state, checked)) = found else {
            ctx.out.push(format!("{label}: not checked yet"));
            ctx.git_unread.push(label.clone());
            continue;
        };
        ctx.changed.extend(state.dirty.iter().map(|line| porcelain_path(line)).filter(|path| !path.is_empty()));
        if !state.barred.is_empty() {
            ctx.git_unread.push(label.clone());
            ctx.out.push(format!("{label} [{checked}]:"));
            ctx.out.extend(state.barred);
            continue;
        }
        let wip = Wip { clean: state.dirty.is_empty() && state.unpushed.is_empty(), dirty: state.dirty, unpushed: state.unpushed, unread: None };
        ctx.out.push(format_wip(&format!("{label} [{checked}]"), WIP_FILES_SHOWN, WIP_COMMITS_SHOWN, &wip));
        if state.fetch_failed {
            ctx.out.push("  !! the last fetch failed: what origin holds is from an earlier one".to_string());
        }
        if let Some((ahead, behind)) = state.distance.filter(|(_, behind)| *behind > 0) {
            let split = if ahead > 0 { " — DIVERGED" } else { "" };
            ctx.out.push(format!("  vs origin: ahead {ahead} / behind {behind}{split}"));
            if ahead > 0 {
                diverged.push(format!("{label} ({checked})"));
            }
        }
    }
    // The banners go to the top, under the first line.
    let mut top: Vec<String> = repos.iter().flat_map(|(repo, _)| locks::lines(ctx, repo)).collect();
    top.extend(banner);
    top.extend(memory::banner(&ctx.call.env, &ctx.root));
    if !diverged.is_empty() {
        top.push(format!("!! DIVERGED FROM ORIGIN: {} — fetch + rebase BEFORE working; two machines hold different history.", diverged.join(", ")));
    }
    let at = ctx.out.len().min(1);
    ctx.out.splice(at..at, top);
}
