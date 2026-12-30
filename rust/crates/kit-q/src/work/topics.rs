//! `q topics` and `q topic <slug>`: the captures of one thread, which `cap topic` labels (scripts/q-topics.mjs).

use std::cmp::Ordering;
use std::sync::LazyLock;

use kit_base::jstext::trim;
use kit_store::cache::trail::{clip, GIST_UNITS};
use kit_store::js::regex;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;
use serde_json::{json, Value};

use super::inbox::TYPE;
use super::scan::{items, Scanned};
use super::Asked;

const DATE_UNITS: usize = 10;

static DATE: LazyLock<Regex> = LazyLock::new(|| regex(r"\d{4}-\d{2}-\d{2}"));
/// The lines `cap` writes under a capture.
static LABEL: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(topic|session|resolved):"));

/// The day of an item: from its file's name, else from its first event.
fn date(item: &Scanned) -> String {
    let named = DATE.find(&item.row.file).map(|date| date.as_str().to_string());
    named.unwrap_or_else(|| item.row.history.first().map(|event| event.ts.chars().take(DATE_UNITS).collect()).unwrap_or_default())
}

fn gist(item: &Scanned) -> String {
    let row = &item.row;
    if let Some(given) = [&row.summary, &row.title].into_iter().find(|text| !text.is_empty()) {
        return clip(given, GIST_UNITS);
    }
    let first = row.body.split('\n').find(|line| !trim(line).is_empty() && !LABEL.is_match(trim(line))).unwrap_or_default();
    clip(&TYPE.replace(first, ""), GIST_UNITS)
}

fn by_date(a: &&Scanned, b: &&Scanned) -> Ordering {
    locale_compare(&date(a), &date(b)).then_with(|| locale_compare(&a.row.file, &b.row.file))
}

/// One row for each topic, the one last added to first.
pub fn topics(asked: &Asked) -> Value {
    let items = items(asked.root);
    let mut threads: Vec<(&str, Vec<&Scanned>)> = Vec::new();
    for item in items.iter().filter(|item| !item.topic.is_empty()) {
        match threads.iter_mut().find(|(topic, _)| *topic == item.topic) {
            Some((_, thread)) => thread.push(item),
            None => threads.push((&item.topic, vec![item])),
        }
    }
    let mut rows: Vec<(String, &str, Value)> = Vec::new();
    for (topic, mut thread) in threads {
        thread.sort_by(by_date);
        let dates: Vec<String> = thread.iter().map(|item| date(item)).filter(|date| !date.is_empty()).collect();
        let last = dates.last().cloned().unwrap_or_default();
        let row = json!({ "topic": topic, "first": dates.first().cloned().unwrap_or_default(), "last": last, "items": thread.len(), "gist": gist(thread[0]) });
        rows.push((last, topic, row));
    }
    rows.sort_by(|(a, one, _), (b, other, _)| locale_compare(b, a).then_with(|| locale_compare(one, other)));
    Value::Array(rows.into_iter().map(|(_, _, row)| row).collect())
}

/// The items of one topic, oldest first. No name lists the items that belong to none.
pub fn topic(asked: &Asked) -> Value {
    let wanted = asked.args.first().map_or("", String::as_str).to_lowercase();
    let items = items(asked.root);
    let mut thread: Vec<&Scanned> = items.iter().filter(|item| item.topic.to_lowercase() == wanted).collect();
    thread.sort_by(by_date);
    let row = |item: &&Scanned| json!({ "id": item.row.id, "date": date(item), "store": item.row.store, "type": item.row.kind, "status": item.row.status, "title": gist(item) });
    Value::Array(thread.iter().map(row).collect())
}
