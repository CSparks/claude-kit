//! `t receipt`: the commits landed in this repo and its submodules since a point in time, and the one line left to fill
//! (scripts/t-receipt.mjs). It writes nothing.

use hook_reply_rules::landed_commits::{landed_since, submodules_of, Window, LAND_SLOT, TURN_SKEW_MS};
use hook_reply_rules::receipt_lines::{commit_line, FILL_LINE};
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::paths::git_root;
use kit_base::Env;
use kit_store::js::iso_string;
use kit_store::turn_state::TurnStore;

use crate::pattern::pattern;
use crate::{Done, Stop, Task};

const SECOND_MS: i64 = 1000;
const MINUTE_MS: i64 = 60 * SECOND_MS;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
/// How far back it looks without another word, and how old a listing of the landing alert may be.
const WINDOW_MS: i64 = HOUR_MS;
const SHORT_SHA: usize = 7;

/// Where the listing starts.
#[derive(Default)]
struct Since {
    since_ms: i64,
    skew_ms: i64,
    /// Only commits of the repo's own user.
    by_user: bool,
    /// Only commits made in this clone: a pulled one is another session's landing.
    own_only: bool,
    /// The commit named as the start, which is not listed.
    start: String,
    label: String,
}

fn duration(text: &str) -> Option<i64> {
    let found = pattern!(r"(?i)^(\d+)([smhd])$").captures(text)?;
    let unit = match found[2].to_lowercase().as_str() {
        "s" => SECOND_MS,
        "m" => MINUTE_MS,
        "h" => HOUR_MS,
        _ => DAY_MS,
    };
    found[1].parse::<i64>().ok()?.checked_mul(unit)
}

fn given(root: &str, since: &str, now_ms: i64, env: &Env) -> Result<Since, String> {
    let sha = git(&["rev-parse", "--verify", "--quiet", &format!("{since}^{{commit}}")], root, env);
    let sha = trim(&sha);
    if !sha.is_empty() {
        let at = git(&["show", "-s", "--format=%ct", sha], root, env);
        let since_ms = trim(&at).parse::<i64>().unwrap_or(0) * SECOND_MS;
        return Ok(Since { since_ms, start: sha.to_string(), label: format!("since commit {} (--since)", &sha[..SHORT_SHA.min(sha.len())]), ..Since::default() });
    }
    match duration(since) {
        Some(ms) => Ok(Since { since_ms: now_ms - ms, label: format!("in the last {since} by any author (--since)"), ..Since::default() }),
        None => Err(format!("t receipt: --since {since} is neither a commit in this repo nor a duration like 30m, 2h, 1d")),
    }
}

/// The turn the landing alert last listed commits of, so both list the same; `None` when that is too long ago.
fn last_listed(root: &str, now_ms: i64, env: &Env) -> Option<Since> {
    let recorded = TurnStore::of(env).read(root, LAND_SLOT)?;
    let time = |key: &str| recorded[key].as_f64().map(|ms| ms as i64);
    let listed = recorded["listed"].as_array().map_or(0, Vec::len);
    let since_ms = time("turnStartMs")?;
    if listed == 0 || now_ms - time("at")? > WINDOW_MS {
        return None;
    }
    let at = iso_string(since_ms);
    let label = format!("since the landing-alert's last listing (turn start {} UTC, {listed} commit(s) listed)", at.get(11..16).unwrap_or_default());
    Some(Since { since_ms, skew_ms: TURN_SKEW_MS, own_only: true, label, ..Since::default() })
}

fn last_hour(now_ms: i64) -> Since {
    let label = "in the last 60 minutes by this git user (the landing-alert gate has no listing inside that window)".to_string();
    Since { since_ms: now_ms - WINDOW_MS, by_user: true, own_only: true, label, ..Since::default() }
}

/// One repo's commits under its name, `None` when none landed.
fn section(repo: &str, name: &str, since: &Since, env: &Env) -> Option<String> {
    let author = if since.by_user { git(&["config", "user.email"], repo, env) } else { String::new() };
    let window = Window { since_ms: since.since_ms, skew_ms: since.skew_ms, author: trim(&author), own_only: since.own_only };
    let mut landed = landed_since(repo, &window, env);
    landed.retain(|commit| commit.sha != since.start);
    let lines: Vec<String> = landed.iter().map(|commit| commit_line(repo, commit, env)).collect();
    (!lines.is_empty()).then(|| format!("{name}:\n{}", lines.join("\n")))
}

pub fn receipt(task: &mut Task) -> Done {
    let (env, now_ms) = (&task.call.env, task.call.now_ms);
    let root = git_root(&task.call.cwd, env);
    if root.is_empty() {
        return Err(Stop::misused("t receipt: not inside a git repository"));
    }
    let since = match task.flags.text("since") {
        Some(since) => given(&root, since, now_ms, env).map_err(Stop::misused)?,
        None => last_listed(&root, now_ms, env).unwrap_or_else(|| last_hour(now_ms)),
    };
    let submodules = submodules_of(&root).into_iter().map(|path| {
        let name = format!("submodule {}", jspath::slashed(&jspath::relative(Style::native(), &root, &path)));
        (path, name)
    });
    let repos = std::iter::once((root.clone(), jspath::basename(Style::native(), &root).to_string())).chain(submodules);
    let sections: Vec<String> = repos.filter_map(|(repo, name)| section(&repo, &name, &since, env)).collect();
    task.say(if sections.is_empty() {
        format!("nothing landed {}", since.label)
    } else {
        format!("Landing receipt, {}\n{}\n{FILL_LINE}", since.label, sections.join("\n"))
    });
    Ok(())
}
