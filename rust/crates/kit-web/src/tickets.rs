//! A project's tickets and the items of its other stores, from the work-item database.

use kit_base::Env;
use kit_store::cache::select::{select, Record};
use kit_store::js::iso_string;
use kit_store::tickets::id_utils::compare_ids;
use serde_json::{json, Value};

use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::request::Request;
use crate::title::{may_be_cut, shown};
use crate::now_ms;

const MOST_HOURS: i64 = 168;
const HOUR_MS: i64 = 3_600_000;
/// A history stamp: `YYYY-MM-DDTHH:MM`, in UTC.
const STAMP: usize = 16;

const TICKETS: &str = "SELECT id, type, status, priority, title, milestone, fts_rowid FROM items WHERE scope = ?1 AND store = 'tickets' AND archived = 0";
/// Done tickets, put away or not, by the last time they were closed.
const CLOSED: &str = "SELECT items.id, items.type, items.status, items.priority, items.title, items.milestone, items.fts_rowid, MAX(history.ts) AS closed_at \
                      FROM items JOIN history ON history.item_id = items.id \
                      WHERE items.scope = ?1 AND items.store = 'tickets' AND items.status = 'done' AND history.event = 'status' AND history.detail LIKE '%→ done%' \
                      GROUP BY items.id HAVING MAX(history.ts) >= ?2";
const STORE: &str = "SELECT id, type, status, title FROM items WHERE scope = ?1 AND store = ?2 AND archived = 0";
const BODY: &str = "SELECT body FROM items_fts WHERE rowid = CAST(?1 AS INTEGER)";

pub fn rows(env: &Env, sql: &str, params: &[&str]) -> Result<Vec<Record>, Fault> {
    select(env, sql, params).map_err(Fault::unread)
}

/// A column as text, "" when it holds none.
pub fn text<'a>(row: &'a Record, column: &str) -> &'a str {
    row.get(column).and_then(Value::as_str).unwrap_or_default()
}

/// A column that names something, or null.
pub fn or_null(row: &Record, column: &str) -> Value {
    Some(text(row, column)).filter(|text| !text.is_empty()).into()
}

/// An item's text after its frontmatter.
pub fn body(env: &Env, row: &Record) -> Result<String, Fault> {
    let place = row.get("fts_rowid").map(Value::to_string).unwrap_or_default();
    Ok(rows(env, BODY, &[&place])?.first().map(|row| text(row, "body").to_string()).unwrap_or_default())
}

fn item(env: &Env, row: &Record) -> Result<Value, Fault> {
    let stored = text(row, "title");
    let title = if may_be_cut(stored) { shown(stored, &body(env, row)?) } else { stored.to_string() };
    let mut item = json!({ "id": row["id"], "type": row["type"], "status": row["status"], "priority": row["priority"], "title": title, "milestone": or_null(row, "milestone") });
    if let Some(at) = row.get("closed_at").and_then(Value::as_str) {
        item["closedAt"] = closed_at(at).into();
    }
    Ok(item)
}

/// A history stamp as an ISO time.
fn closed_at(stamp: &str) -> String {
    if stamp.contains('T') { format!("{stamp}:00Z") } else { format!("{stamp}T00:00:00Z") }
}

fn hours(asked: &Request) -> Result<Option<i64>, Fault> {
    let Some(text) = asked.asked("closedWithinHours") else { return Ok(None) };
    let whole = text.bytes().all(|byte| byte.is_ascii_digit());
    let hours = text.parse().ok().filter(|hours| whole && (1..=MOST_HOURS).contains(hours));
    hours.map(Some).ok_or_else(|| Fault::request(format!("closedWithinHours must be a whole number of hours from 1 to {MOST_HOURS}")))
}

fn sorted(mut items: Vec<Value>) -> Vec<Value> {
    let id = |item: &Value| item["id"].as_str().unwrap_or_default().to_string();
    items.sort_by(|a, b| compare_ids(&id(a), &id(b)));
    items
}

/// The board's tickets, of one status when it is asked for. With a number of hours, the done ones are those closed in them.
pub fn list(env: &Env, project: &Project, asked: &Request) -> Result<Reply, Fault> {
    let (hours, status) = (hours(asked)?, asked.asked("status"));
    let mut found = rows(env, TICKETS, &[&project.key])?;
    if let Some(hours) = hours {
        found.retain(|row| text(row, "status") != "done");
        let since = iso_string(now_ms() - hours * HOUR_MS);
        found.extend(rows(env, CLOSED, &[&project.key, &since[..STAMP]])?);
    }
    found.retain(|row| status.is_none_or(|status| text(row, "status") == status));
    let items = sorted(found.iter().map(|row| item(env, row)).collect::<Result<_, _>>()?);
    let count = items.len();
    Ok(Reply::data(items.into(), json!({ "count": count, "status": status, "closedWithinHours": hours })))
}

/// The items of the store `questions`, `decisions`, `inbox` or `notes`.
pub fn others(env: &Env, project: &Project, store: &str) -> Result<Reply, Fault> {
    let items: Vec<Value> = rows(env, STORE, &[&project.key, store])?.into_iter().map(Value::Object).collect();
    let count = items.len();
    Ok(Reply::data(sorted(items).into(), json!({ "count": count, "store": store })))
}
