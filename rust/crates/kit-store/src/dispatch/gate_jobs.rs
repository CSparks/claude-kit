//! The capability table as `q gates agent` prints it (hooks/lib/gate-jobs.mjs). An unreadable table is an error, never
//! an empty one.

use std::io;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;
use serde_json::{Map, Value};

use super::{len16, slice16, string_or_empty, truthy, JS_SPACE};
use crate::kit_data::kit_data_text;
use crate::tickets::dispatch_ladder::{ladder_root, parse_ladder, Ladder};
use crate::tickets::js_text::locale_compare;
use crate::tickets::model_tag::Definitions;

pub const RESOLVE_COMMAND: &str = "node \"$HOME/.claude/claude-kit-runtime/current/scripts/dispatch-ladder.mjs\" resolve";

const KIT_PREFIX: &str = "claude-kit:";
const ID_COLUMN: usize = 18;
const FAMILY_COLUMN: usize = 24;
const MAX_USE: usize = 100;
const NOT_AN_AGENT: &str = "README";

static USE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?:;|\.)[{JS_SPACE}]")).expect("fixed pattern"));

/// The kit's capability table (`readLadder`).
pub fn read_ladder(definitions: &Definitions) -> io::Result<Ladder> {
    let Definitions { env, kit_root } = *definitions;
    let text = kit_data_text(kit_root, ladder_root(env, kit_root), &[".ai", "config.yml"], env)?;
    Ok(parse_ladder(&text))
}

/// The capability table's job ids, in table order.
pub fn job_ids(definitions: &Definitions) -> io::Result<Vec<String>> {
    Ok(read_ladder(definitions)?.jobs.keys().cloned().collect())
}

fn names_in(dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".md").map(str::to_string))
        .filter(|n| n != NOT_AN_AGENT)
        .collect();
    names.sort();
    names
}

fn family_text(row: Option<&Map<String, Value>>) -> String {
    let Some(row) = row else {
        return "not in the table".to_string();
    };
    let family = string_or_empty(row.get("family"));
    let fallback = string_or_empty(row.get("fallback"));
    let fallback = if fallback.is_empty() { String::new() } else { format!(" (fallback {fallback})") };
    let explicit = if truthy(row.get("explicit_only")) { " explicit only" } else { "" };
    format!("{family}{fallback}{explicit}")
}

fn pad_end(text: String, width: usize) -> String {
    let spaces = width.saturating_sub(len16(&text));
    text + &" ".repeat(spaces)
}

fn use_text(row: Option<&Map<String, Value>>) -> String {
    let said = string_or_empty(row.and_then(|r| r.get("use")));
    let first = USE_END.split(&said).next().unwrap_or("");
    slice16(first, 0, MAX_USE)
}

/// Printable lines: the jobs, then each agent type's default job; `root` adds its `.claude/agents`.
pub fn jobs_section(definitions: &Definitions, root: Option<&str>) -> io::Result<Vec<String>> {
    let ladder = read_ladder(definitions)?;
    let style = Style::native();
    let mut dirs = vec![(jspath::join(style, &[definitions.kit_root, "agents"]), KIT_PREFIX)];
    let root = root.filter(|r| !r.is_empty());
    if let Some(root) = root {
        dirs.push((jspath::join(style, &[root, ".claude", "agents"]), ""));
    }
    let mut types: Vec<(String, String)> = dirs.iter().flat_map(|(dir, prefix)| names_in(dir).into_iter().map(move |name| (format!("{prefix}{name}"), name))).collect();
    types.sort_by(|a, b| locale_compare(&a.0, &b.0));
    let row = |job: &str| ladder.jobs.get(job).and_then(Value::as_object);
    let mut lines = vec!["JOBS (the capability table, kit .ai/config.yml dispatch.jobs: dispatch the job's family, or omit model; a family outside it is blocked)".to_string()];
    lines.extend(ladder.jobs.keys().map(|id| pad_end(format!("  {id}"), ID_COLUMN) + &pad_end(family_text(row(id)), FAMILY_COLUMN) + &use_text(row(id))));
    lines.push("AGENT TYPE DEFAULT JOBS (a dispatch without [job: <id>] takes the type's own)".to_string());
    for (kind, name) in types {
        let job = definitions.definition_job(root.unwrap_or(""), &name);
        if !job.is_empty() {
            lines.push(pad_end(format!("  {kind}"), ID_COLUMN + FAMILY_COLUMN) + &format!("{job} -> {}", family_text(row(&job))));
        }
    }
    lines.push(format!("Resolve one: {RESOLVE_COMMAND} --job <job>   (or --type <ticket type>)"));
    Ok(lines)
}
