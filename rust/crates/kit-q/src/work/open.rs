//! `q open [scope] [--status todo,doing,review] [--limit N]`: the items still to be done (scripts/q-open-args.mjs).

use kit_base::jstext::{cmp_utf16, trim};
use kit_base::local_files;
use kit_store::cache::select::Record;
use kit_store::js::number;
use kit_store::questions::question_asks::asked_entries;
use kit_store::tickets::id_utils::compare_ids;
use serde_json::Value;

use super::{text_of, Asked, OPEN};
use crate::{item_file, Stop};

const QUESTION: &str = "Q";

struct Wanted {
    scope: Option<String>,
    statuses: Vec<String>,
    /// 0 keeps every row.
    limit: usize,
}

/// The value of `option`, written behind it or behind `=`. `None` when `arg` is another word.
fn value(option: &str, arg: &str, next: &mut impl Iterator<Item = String>) -> Option<Option<String>> {
    if arg == option {
        return Some(next.next());
    }
    arg.strip_prefix(option)?.strip_prefix('=').map(|value| Some(value.to_string()))
}

fn read(args: &[String]) -> Result<Wanted, Stop> {
    let mut wanted = Wanted { scope: None, statuses: OPEN.map(str::to_string).to_vec(), limit: 0 };
    let mut args = args.iter().cloned();
    let told = |raw: &Option<String>| raw.clone().unwrap_or_else(|| "undefined".to_string());
    while let Some(arg) = args.next() {
        if let Some(raw) = value("--limit", &arg, &mut args) {
            let most = raw.as_deref().map_or(f64::NAN, number);
            if most < 0.0 || !most.is_finite() || most.fract() != 0.0 {
                return Err(Stop::message(format!("--limit takes a count (0 = all); got '{}'", told(&raw))));
            }
            wanted.limit = most as usize;
        } else if let Some(raw) = value("--status", &arg, &mut args) {
            wanted.statuses = raw.as_deref().unwrap_or_default().split(',').map(trim).filter(|status| !status.is_empty()).map(str::to_string).collect();
            let unknown: Vec<&str> = wanted.statuses.iter().map(String::as_str).filter(|status| !OPEN.contains(status)).collect();
            if wanted.statuses.is_empty() || !unknown.is_empty() {
                let got = if unknown.is_empty() { told(&raw) } else { unknown.join(",") };
                return Err(Stop::message(format!("--status takes {} (comma list); got '{got}'", OPEN.join("|"))));
            }
        } else {
            wanted.scope.get_or_insert(arg);
        }
    }
    Ok(wanted)
}

/// A question already put to someone says so behind its title.
fn with_asked(asked: &Asked, mut row: Record) -> Value {
    if text_of(&row, "type") == QUESTION {
        let file = item_file::find(asked.ctx, text_of(&row, "id"), asked.root);
        let last = file.and_then(|file| local_files::read(&file).ok()).and_then(|bytes| asked_entries(&String::from_utf8_lossy(&bytes)).pop());
        if let Some(ask) = last {
            let label = format!("ASKED: {} {}", ask.session, ask.date);
            let title = [text_of(&row, "title"), label.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("  ");
            row.insert("title".to_string(), Value::from(title));
        }
    }
    Value::Object(row)
}

pub fn open(asked: &Asked) -> Result<Value, Stop> {
    let wanted = read(asked.args)?;
    let scope = asked.scope(wanted.scope.as_deref());
    let sql = format!(
        "SELECT i.id, i.type, i.status, i.priority, i.title FROM items i
         WHERE i.status IN ({}) AND i.archived = 0
           AND NOT EXISTS (SELECT 1 FROM links l WHERE l.from_id = i.id AND l.rel = 'superseded_by'){}",
        vec!["?"; wanted.statuses.len()].join(","),
        if scope.is_empty() { "" } else { " AND i.scope = ?" }
    );
    let params: Vec<&str> = wanted.statuses.iter().map(String::as_str).chain(Some(scope.as_str()).filter(|scope| !scope.is_empty())).collect();
    let mut rows = asked.select(&sql, &params)?;
    rows.sort_by(|a, b| cmp_utf16(text_of(a, "priority"), text_of(b, "priority")).then_with(|| compare_ids(text_of(a, "id"), text_of(b, "id"))));
    if wanted.limit > 0 {
        rows.truncate(wanted.limit);
    }
    Ok(Value::Array(rows.into_iter().map(|row| with_asked(asked, row)).collect()))
}
