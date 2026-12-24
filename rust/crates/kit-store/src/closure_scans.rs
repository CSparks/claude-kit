//! The scans behind the closure nags (hooks/lib/closure-scans.mjs): untriaged inbox, review queue, stale `doing`
//! tickets. Every one gives the clean result on any error.

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::{self, FileStat};
use kit_base::{jstext, time, Env};
use serde_json::{json, Value};

use crate::config::{uat_default, unquote};
use crate::js::{self, pattern, DOT};

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InboxScan {
    pub total: usize,
    pub stale: usize,
    pub oldest_days: i64,
}

/// `.ai/inbox/*.md` but the README; `stale` counts files at least `threshold_days` old.
pub fn scan_inbox(root: &str, threshold_days: i64, now_ms: i64) -> InboxScan {
    let mut out = InboxScan::default();
    let dir = join(&[root, ".ai", "inbox"]);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    for name in entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()) {
        if !name.ends_with(".md") || name == "README.md" {
            continue;
        }
        let Some(age) = time::age_days(&join(&[&dir, &name]), now_ms) else {
            continue;
        };
        out.total += 1;
        out.oldest_days = out.oldest_days.max(age);
        if age >= threshold_days {
            out.stale += 1;
        }
    }
    out
}

/// The frontmatter fields the scans need, as the cache the JavaScript shares holds them.
fn ticket_head(path: &str) -> Value {
    let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let fm = pattern!(r"^---\n([\s\S]*?)\n---").captures(&text).map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
    let pick = |key: &str| {
        let re = js::regex(&format!(r"(?m)^{key}:[ \t]*({DOT}*)"));
        re.captures(fm).map_or(String::new(), |c| unquote(jstext::trim(&c[1])).to_string())
    };
    json!({ "status": pick("status"), "uat": pick("uat"), "id": pick("id"), "updated": pick("updated") })
}

struct Head {
    value: Value,
    file: FileStat,
}

impl Head {
    fn field(&self, key: &str) -> &str {
        self.value.get(key).and_then(Value::as_str).unwrap_or("")
    }

    fn id(&self) -> String {
        match self.field("id") {
            "" => self.file.name.strip_suffix(".md").unwrap_or(&self.file.name).to_string(),
            id => id.to_string(),
        }
    }
}

/// Every ticket's head, answered from the stat-keyed cache so an unchanged ticket is never opened.
fn ticket_heads(root: &str, env: &Env, kit_root: &str) -> Vec<Head> {
    let dir = join(&[root, ".ai", "tickets"]);
    let files = stat_cache::stat_markdown_files(&dir, |n| n.starts_with('_') || n == "INDEX.md");
    let name = format!("ticket-heads-{}", stat_cache::path_key(&dir));
    let heads = stat_cache::stat_cached(&stat_cache::cache_dir(env, kit_root), &name, &files, ticket_head);
    heads.into_iter().zip(files).map(|(value, file)| Head { value, file }).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReviewQueue {
    pub count: usize,
    pub oldest_days: i64,
    pub ids: Vec<String>,
}

/// Tickets in `review` whose UAT resolves `required`: the ones waiting on the human.
pub fn scan_review_queue(root: &str, now_ms: i64, env: &Env, kit_root: &str) -> ReviewQueue {
    let mut out = ReviewQueue::default();
    let default = uat_default(root);
    for head in ticket_heads(root, env, kit_root) {
        let uat = match head.field("uat") {
            "" => default.as_str(),
            uat => uat,
        };
        if head.field("status") != "review" || uat != "required" {
            continue;
        }
        out.count += 1;
        out.ids.push(head.id());
        let age = ((now_ms as f64 - head.file.mtime_ms) / time::MS_PER_DAY as f64).floor() as i64;
        out.oldest_days = out.oldest_days.max(age);
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaleDoing {
    pub count: usize,
    pub ids: Vec<String>,
    pub oldest_ms: f64,
}

/// Tickets in `doing` whose `updated:` stamp, else file time, is at least `threshold_ms` old.
pub fn scan_stale_doing_tickets(root: &str, threshold_ms: f64, now_ms: i64, utc_offset_secs: i32, env: &Env, kit_root: &str) -> StaleDoing {
    let mut out = StaleDoing::default();
    for head in ticket_heads(root, env, kit_root) {
        if head.field("status") != "doing" {
            continue;
        }
        let stamped = js::date_parse(head.field("updated"), utc_offset_secs).map_or(0.0, |at| (now_ms - at) as f64);
        let age = if stamped == 0.0 { now_ms as f64 - head.file.mtime_ms } else { stamped };
        if age < threshold_ms {
            continue;
        }
        out.count += 1;
        out.ids.push(head.id());
        out.oldest_ms = out.oldest_ms.max(age);
    }
    out
}
