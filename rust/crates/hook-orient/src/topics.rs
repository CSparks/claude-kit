//! The topics of the catch-all store (scripts/q-topics.mjs): the label each capture carries, newest first.

use std::collections::HashMap;

use kit_store::cache::{fronts, project_documents, Document, Wanted};

use crate::decision_facts::scope;
use crate::Ctx;

const TOPICS_SHOWN: usize = 5;
const DATE_CHARS: usize = 10;

/// `YYYY-MM-DD` at `at`, when that is what stands there.
fn date_at(text: &str, at: usize) -> Option<&str> {
    let found = text.get(at..at + DATE_CHARS)?;
    found.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }).then_some(found)
}

/// The date an item was captured: the one in its file name, else its first History line's.
fn date_of(item: &Document) -> String {
    let named = (0..item.file.len()).find_map(|at| date_at(&item.file, at));
    let logged = || item.body.lines().find_map(|line| line.strip_prefix("- [").and_then(|rest| date_at(rest, 0)));
    named.or_else(logged).unwrap_or("").to_string()
}

/// The `topic:` line cap writes in a body.
fn body_topic(body: &str) -> &str {
    body.lines().find_map(|line| line.strip_prefix("topic:")).map_or("", |rest| rest.trim().trim_matches(['"', '\'']))
}

/// The `topics:` line of the store at `root`; `None` when no item has a topic.
pub fn line(ctx: &Ctx, root: &str) -> Result<Option<String>, String> {
    let env = &ctx.call.env;
    let found = project_documents(env, root, &[], &[]).map_err(|why| why.to_string())?;
    let wanted = Wanted { keys: &["topic"], ..Wanted::default() };
    let labelled: HashMap<String, String> =
        fronts(env, &scope(root), &wanted).map_err(|why| why.to_string())?.into_iter().map(|f| (f.id.clone(), f.field("topic").to_string())).collect();
    // Per topic, its items and the newest date.
    let mut topics: HashMap<String, (usize, String)> = HashMap::new();
    for item in &found {
        let front = labelled.get(&item.id).map_or("", String::as_str);
        let topic = if front.is_empty() { body_topic(&item.body) } else { front };
        if topic.is_empty() {
            continue;
        }
        let entry = topics.entry(topic.to_string()).or_default();
        entry.0 += 1;
        entry.1 = std::mem::take(&mut entry.1).max(date_of(item));
    }
    let mut rows: Vec<(String, (usize, String))> = topics.into_iter().collect();
    rows.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then_with(|| a.0.cmp(&b.0)));
    let shown: Vec<String> = rows.iter().take(TOPICS_SHOWN).map(|(topic, (items, last))| format!("{topic} ({items}, {last})")).collect();
    Ok((!shown.is_empty()).then(|| format!("topics: {}   [q topics]", shown.join(" · "))))
}
