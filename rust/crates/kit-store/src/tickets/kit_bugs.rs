//! The open kit tickets no agent holds yet, as `openKitBugPage` of scripts/kit-bug.mjs lists them. The database finds
//! them; the file of each one found is opened for what the tables lack (labels, asked, created). Filing stays
//! JavaScript.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::cache::{fronts, project_items, Query, Unavailable, Wanted};
use crate::registry::{read_registry, registry_path};
use crate::tickets::id_utils::read_id_config;

/// A claim nobody touched this long belongs to a dead agent.
pub const CLAIM_TTL_MS: i64 = 4 * 60 * 60 * 1000;
const PRIORITY_ORDER: [&str; 4] = ["critical", "high", "medium", "low"];
const CLOSED: [&str; 3] = ["review", "done", "superseded"];
const ARCHIVE: &str = "tickets/archive/";
const KIT_LABELS: [&str; 2] = ["kit-bug", "kit-feature"];
const QUEUE_LABEL: &str = "kit-queue";

static ANY_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^labels:[^\r\n]*kit-(?:bug|feature)").expect("fixed pattern"));
static QUEUED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^labels:[^\r\n]*(?-u:\b)kit-queue(?-u:\b)").expect("fixed pattern"));

fn field(key: &str, value: &str) -> Regex {
    Regex::new(&format!(r"(?m)^{key}:\s*({value})")).expect("fixed pattern")
}

static ASKED: LazyLock<Regex> = LazyLock::new(|| field("asked", "[0-9]+"));
static CREATED: LazyLock<Regex> = LazyLock::new(|| field("created", r"\S+"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitBug {
    pub id: String,
    pub title: String,
    pub priority: String,
    pub queued: bool,
    asked: u64,
    created: i64,
}

/// The kit's store: `CLAUDE_KIT_BUG_STORE` when set, else the `claude-kit` project of the registry.
pub fn kit_store_root(env: &Env) -> Option<String> {
    let adopted = |dir: &str| Path::new(&jspath::join(Style::native(), &[dir, ".ai", "config.yml"])).exists();
    if let Some(forced) = env.non_empty("CLAUDE_KIT_BUG_STORE") {
        return adopted(forced).then(|| forced.to_string());
    }
    let registry = read_registry(&registry_path(env));
    registry.project("claude-kit").filter(|dir| adopted(dir)).map(str::to_string)
}

fn claimed(path: &str, now_ms: i64) -> bool {
    let touched = fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    touched.is_some_and(|at| now_ms - (at.as_millis() as i64) < CLAIM_TTL_MS)
}

/// The open, unclaimed kit tickets among `ids`, most urgent first: priority, then most asked, then newest.
pub fn open_bugs_among(env: &Env, now_ms: i64, ids: &[&str]) -> Result<Vec<KitBug>, Unavailable> {
    let Some(root) = kit_store_root(env) else { return Ok(Vec::new()) };
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let found = project_items(env, &root, Query { stores: &["tickets"], ids, ..Query::default() })?;
    let mut bugs = Vec::new();
    for (item, path) in found {
        if item.file.starts_with(ARCHIVE) || CLOSED.contains(&item.status.as_str()) || (item.status == "doing" && claimed(&path, now_ms)) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        if !ANY_LABEL.is_match(&text) {
            continue;
        }
        let value = |re: &Regex| re.captures(&text).map_or("", |c| c.get(1).map_or("", |m| m.as_str())).to_string();
        bugs.push(KitBug {
            queued: QUEUED.is_match(&text),
            asked: value(&ASKED).parse().unwrap_or(1),
            created: date_parse(&value(&CREATED), 0).unwrap_or(0),
            id: item.id,
            title: item.title,
            priority: item.priority,
        });
    }
    sort_by_urgency(&mut bugs);
    Ok(bugs)
}

fn sort_by_urgency(bugs: &mut [KitBug]) {
    let rank = |p: &str| PRIORITY_ORDER.iter().position(|known| *known == p).unwrap_or(PRIORITY_ORDER.len());
    bugs.sort_by(|a, b| rank(&a.priority).cmp(&rank(&b.priority)).then(b.asked.cmp(&a.asked)).then(b.created.cmp(&a.created)));
}

/// Every open, unclaimed kit ticket, and how many tickets the database has not read the labels of.
#[derive(Debug, Default)]
pub struct OpenBugs {
    pub bugs: Vec<KitBug>,
    pub unread: usize,
}

/// As the database has them now, most urgent first. No ticket file is opened.
pub fn open_bugs(env: &Env, now_ms: i64) -> Result<OpenBugs, Unavailable> {
    let Some(root) = kit_store_root(env) else { return Ok(OpenBugs::default()) };
    let ai = jspath::join(Style::native(), &[&root, ".ai"]);
    let scope = read_id_config(Path::new(&ai)).key;
    let mut found = OpenBugs::default();
    for ticket in fronts(env, &scope, &Wanted { stores: &["tickets"], keys: &["labels"], in_force: false })? {
        if ticket.file.starts_with(ARCHIVE) || CLOSED.contains(&ticket.status.as_str()) {
            continue;
        }
        if ticket.fields.is_none() {
            found.unread += 1;
            continue;
        }
        let labels = ticket.field("labels");
        let path = jspath::join(Style::native(), &[&ai, &ticket.file]);
        if !KIT_LABELS.iter().any(|label| labels.contains(label)) || (ticket.status == "doing" && claimed(&path, now_ms)) {
            continue;
        }
        found.bugs.push(KitBug {
            queued: ticket.list("labels").iter().any(|label| label == QUEUE_LABEL),
            asked: ticket.field("asked").parse().unwrap_or(1),
            created: date_parse(ticket.field("created"), 0).unwrap_or(0),
            priority: ticket.field("priority").to_string(),
            id: ticket.id,
            title: ticket.title,
        });
    }
    sort_by_urgency(&mut found.bugs);
    Ok(found)
}
