//! The scans behind the closure nags (hooks/lib/closure-scans.mjs): untriaged inbox, review queue, stale `doing`
//! tickets. The items come from the database; a ticket in `review` or `doing` is opened for the field it lacks.

use kit_base::jstext;
use kit_base::{time, Env};

use crate::cache::{project_items, Item, Query, Unavailable};
use crate::config::{uat_default, unquote};
use crate::js::{self, pattern, DOT};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InboxScan {
    pub total: usize,
    pub stale: usize,
    pub oldest_days: i64,
}

/// True for a file directly in its store folder, so an archived item is not counted.
pub fn is_live(item: &Item) -> bool {
    item.file.matches('/').count() == 1
}

fn age_days(item: &Item, now_ms: i64) -> i64 {
    ((now_ms as f64 - item.mtime_ms) / time::MS_PER_DAY as f64).floor() as i64
}

/// The inbox notes; `stale` counts those at least `threshold_days` old.
pub fn scan_inbox(env: &Env, root: &str, threshold_days: i64, now_ms: i64) -> Result<InboxScan, Unavailable> {
    let mut out = InboxScan::default();
    let found = project_items(env, root, Query { stores: &["inbox"], ..Query::default() })?;
    for (item, _) in found.iter().filter(|(item, _)| is_live(item) && !item.file.ends_with("/README.md")) {
        let age = age_days(item, now_ms);
        out.total += 1;
        out.oldest_days = out.oldest_days.max(age);
        if age >= threshold_days {
            out.stale += 1;
        }
    }
    Ok(out)
}

/// The live tickets of one status, each with its frontmatter's `uat` and `updated`.
fn tickets_in(env: &Env, root: &str, status: &str) -> Result<Vec<(Item, String, String)>, Unavailable> {
    let found = project_items(env, root, Query { stores: &["tickets"], statuses: &[status], ..Query::default() })?;
    let live = found.into_iter().filter(|(item, _)| is_live(item));
    Ok(live
        .map(|(item, path)| {
            let text = std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
            let fm = pattern!(r"^---\r?\n([\s\S]*?)\r?\n---").captures(&text).map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
            let pick = |key: &str| {
                let re = js::regex(&format!(r"(?m)^{key}:[ \t]*({DOT}*)"));
                re.captures(fm).map_or(String::new(), |c| unquote(jstext::trim(&c[1])).to_string())
            };
            let (uat, updated) = (pick("uat"), pick("updated"));
            (item, uat, updated)
        })
        .collect())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReviewQueue {
    pub count: usize,
    pub oldest_days: i64,
    pub ids: Vec<String>,
}

/// Tickets in `review` whose UAT resolves `required`: the ones waiting on the human.
pub fn scan_review_queue(env: &Env, root: &str, now_ms: i64) -> Result<ReviewQueue, Unavailable> {
    let mut out = ReviewQueue::default();
    let default = uat_default(root);
    for (item, uat, _) in tickets_in(env, root, "review")? {
        let uat = if uat.is_empty() { default.as_str() } else { uat.as_str() };
        if uat != "required" {
            continue;
        }
        out.count += 1;
        out.oldest_days = out.oldest_days.max(age_days(&item, now_ms));
        out.ids.push(item.id);
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaleDoing {
    pub count: usize,
    pub ids: Vec<String>,
    pub oldest_ms: f64,
}

/// Tickets in `doing` whose `updated:` stamp, else file time, is at least `threshold_ms` old.
pub fn scan_stale_doing_tickets(env: &Env, root: &str, threshold_ms: f64, now_ms: i64, utc_offset_secs: i32) -> Result<StaleDoing, Unavailable> {
    let mut out = StaleDoing::default();
    for (item, _, updated) in tickets_in(env, root, "doing")? {
        let stamped = js::date_parse(&updated, utc_offset_secs).map_or(0.0, |at| (now_ms - at) as f64);
        let age = if stamped == 0.0 { now_ms as f64 - item.mtime_ms } else { stamped };
        if age < threshold_ms {
            continue;
        }
        out.count += 1;
        out.ids.push(item.id);
        out.oldest_ms = out.oldest_ms.max(age);
    }
    Ok(out)
}
