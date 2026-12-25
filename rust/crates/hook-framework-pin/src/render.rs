//! The session-start block for one framework submodule (framework-pin/render.mjs): a plain text block with one `!!`
//! line per condition that needs the session's attention.

use hook_session_rules::framework_pin::state::PinState;

use crate::delta::Delta;
use crate::slow::Slow;

const SHORT: usize = 7;
const MS_PER_MIN: i64 = 60_000;
const MIN_PER_HOUR: i64 = 60;
const HOURS_PER_DAY: i64 = 24;
const SHOWN_PATHS: usize = 3;

pub struct Block<'a> {
    pub name: &'a str,
    pub state: &'a PinState,
    pub delta: &'a Delta,
    /// The last background answer, None before the first.
    pub known: Option<&'a Slow>,
    pub skip: bool,
    pub held: bool,
    pub others: &'a [(String, String)],
    pub hooks: &'a str,
    pub fetch_age_ms: Option<i64>,
    /// The submodule's path in the project.
    pub sub_path: &'a str,
}

const STALE_AFTER_MS: i64 = 24 * 60 * 60 * 1000;

/// The fetch runs behind the start, so a session on refs older than a day, or never fetched, is told before it trusts
/// them.
fn stale_line(block: &Block) -> Option<String> {
    if block.state.unverified || block.fetch_age_ms.is_some_and(|age| age <= STALE_AFTER_MS) {
        return None;
    }
    let when = match block.fetch_age_ms {
        Some(_) => format!("was last fetched {}", age_text(block.fetch_age_ms)),
        None => "was never fetched here".to_string(),
    };
    Some(format!(
        "!! origin/main of {} {when}: run `git -C {} fetch origin main` before trusting this",
        block.name, block.sub_path
    ))
}

fn short(sha: &str) -> &str {
    if sha.is_empty() {
        "none"
    } else {
        sha.get(..SHORT).unwrap_or(sha)
    }
}

fn list(items: &[String], shown: usize) -> String {
    let mut out = items.iter().take(shown).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > shown {
        out.push_str(&format!(" +{} more", items.len() - shown));
    }
    out
}

fn plural(n: u64, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn rounded(value: i64, unit: i64) -> i64 {
    (value + unit / 2) / unit
}

fn age_text(ms: Option<i64>) -> String {
    let Some(ms) = ms else { return "a fetch that never ran here".to_string() };
    let ago = |n: i64, word: &str| format!("{} ago", plural(n.unsigned_abs(), word));
    let minutes = rounded(ms.max(0), MS_PER_MIN);
    if minutes < MIN_PER_HOUR {
        return ago(minutes, "minute");
    }
    let hours = rounded(minutes, MIN_PER_HOUR);
    if hours < HOURS_PER_DAY {
        ago(hours, "hour")
    } else {
        ago(rounded(hours, HOURS_PER_DAY), "day")
    }
}

/// What the header says of the fetch.
fn fetch_note(block: &Block) -> String {
    if block.skip || block.state.unverified {
        return " | fetch skipped".to_string();
    }
    match block.known {
        Some(known) if known.fetch_failed.is_some() => format!(" | fetch {}", known.checked),
        _ => " | fetch under way".to_string(),
    }
}

/// The forecast, when it was made for the pin and origin/main shown.
fn current<'a>(block: &Block<'a>) -> Option<&'a Slow> {
    let state = block.state;
    block.known.filter(|k| !block.held && k.gitlink == state.gitlink && k.origin == state.origin)
}

fn alerts(block: &Block) -> Vec<String> {
    let Block { name, state, .. } = block;
    let mut out = Vec::new();
    if let Some(Some(reason)) = block.known.and_then(|k| k.fetch_failed.as_ref()) {
        out.push(format!("!! FETCH FAILED ({reason}): judged against refs from {}", age_text(block.fetch_age_ms)));
    }
    if state.unverified {
        out.push(format!("!! git was not run in {name}: its git paths or config are not plain, so nothing is fetched or wired and the pin is not judged"));
    } else if state.unread {
        out.push(format!("!! git did not answer in time in {name}: what is shown is incomplete"));
    } else if state.origin.is_empty() {
        out.push(format!("!! the {name} submodule has no origin/main ref to compare the pin with"));
    }
    if state.behind > 0 {
        out.push(format!("!! {name} is BEHIND origin/main by {}: pull and pin now (KIT-D141)", plural(state.behind, "commit")));
    }
    if !state.gitlink.is_empty() && !state.origin.is_empty() && state.gitlink_known && !state.gitlink_on_origin {
        out.push(format!("!! the recorded pin {} is not on origin/main", short(&state.gitlink)));
    }
    let tree = &state.tree;
    let mut work = Vec::new();
    if !tree.tracked_edits.is_empty() {
        work.push(plural(tree.tracked_edits.len() as u64, "tracked edit"));
    }
    if !tree.untracked.is_empty() {
        work.push(plural(tree.untracked.len() as u64, "untracked file"));
    }
    if !tree.local_commits.is_empty() {
        work.push(format!("{} not on origin/main", plural(tree.local_commits.len() as u64, "local commit")));
    }
    if !work.is_empty() {
        out.push(format!("!! LOCAL {} WORK: {}", name.to_uppercase(), work.join(", ")));
    }
    if let Some(made) = current(block).map(|k| &k.forecast) {
        if !made.overlaps.is_empty() {
            out.push(format!("!! CONFLICT FORECAST: your edits overlap upstream in {}", list(&made.overlaps, SHOWN_PATHS)));
        }
        if !made.collisions.is_empty() {
            out.push(format!(
                "!! CONFLICT FORECAST: untracked {} would collide with files origin/main adds",
                list(&made.collisions, SHOWN_PATHS)
            ));
        }
        if made.merge == "conflicts" {
            let files = list(&made.merge_files, SHOWN_PATHS);
            let files = if files.is_empty() { "unlisted paths".to_string() } else { files };
            out.push(format!("!! CONFLICT FORECAST: your local commits conflict with origin/main in {files}"));
        }
    }
    out
}

fn delta_lines(block: &Block) -> Vec<String> {
    let Block { state, delta, .. } = block;
    if state.behind == 0 {
        return Vec::new();
    }
    let mut out = vec![format!("delta {}..{}: {}", short(&state.gitlink), short(&state.origin), plural(state.behind, "commit"))];
    out.extend(delta.subjects.iter().map(|s| format!("  {s}")));
    if delta.more > 0 {
        out.push(format!("  +{} more", delta.more));
    }
    if !delta.crates.is_empty() {
        out.push(format!("changed crates: {}", list(&delta.crates, delta.crates.len())));
    }
    if !delta.may_break.is_empty() {
        out.push(format!("may break: {} (a build confirms)", list(&delta.may_break, delta.may_break.len())));
    } else if !delta.crates.is_empty() {
        out.push("may break: none of your crates depend on them".to_string());
    }
    if delta.wide {
        out.push("a workspace-level file changed: a full build check is the safe scope".to_string());
    }
    out
}

/// The forecast's age, or that there is none yet where one would matter.
fn forecast_line(block: &Block) -> Option<String> {
    let tree = &block.state.tree;
    let matters = block.state.behind > 0 || !tree.local_commits.is_empty();
    if block.held || !matters {
        return None;
    }
    Some(match current(block) {
        Some(known) => format!("conflict forecast {}", known.checked),
        None => "conflict forecast: not worked out yet for this pin; a later session start has it".to_string(),
    })
}

pub fn render(block: &Block) -> String {
    let state = block.state;
    let head = if !state.tree.head.is_empty() && state.tree.head != state.gitlink {
        let on = if state.tree.branch.is_empty() { String::new() } else { format!(" on {}", state.tree.branch) };
        format!(", checkout {}{on}", short(&state.tree.head))
    } else {
        String::new()
    };
    let mut lines = vec![
        "--- FRAMEWORK PIN (KIT-D141) ---".to_string(),
        format!(
            "{}: pin {} | origin/main {} | behind {} / ahead {}{head}{}",
            block.name,
            short(&state.gitlink),
            short(&state.origin),
            state.behind,
            state.ahead,
            fetch_note(block)
        ),
    ];
    if block.held {
        lines.push("broker holds the tree: reported from the recorded pin and origin/main only".to_string());
    }
    lines.extend(delta_lines(block));
    lines.extend(alerts(block));
    lines.extend(stale_line(block));
    lines.extend(forecast_line(block));
    if !block.hooks.is_empty() {
        lines.push(block.hooks.to_string());
    }
    if !block.others.is_empty() {
        let others: Vec<String> = block.others.iter().map(|(name, sha)| format!("{name} {}", short(sha))).collect();
        lines.push(format!("other consumers' pins: {}", others.join(", ")));
    }
    lines.join("\n")
}
