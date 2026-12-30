//! `q inbox [scope] [--older-than 3d]` and `q confirmations`: the captures nobody has sorted yet, oldest first
//! (scripts/q-inbox.mjs).

use std::collections::HashMap;
use std::path::Path;

use kit_base::jstext::trim;
use kit_base::time::{utc_day, MS_PER_DAY};
use kit_store::cache::fill::stores;
use kit_store::cache::select::Record;
use kit_store::cache::trail::{clip, GIST_UNITS};
use kit_store::js::regex;
use kit_store::tickets::id_utils::read_id_config;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

use super::{text_of, Asked};
use crate::ctx::join;
use crate::Stop;

/// A capture this old needs a person.
pub const CONFIRMATION_DAYS: f64 = 3.0;
const HOURS_A_DAY: f64 = 24.0;
const MS_PER_HOUR: i64 = 3_600_000;
const MS_PER_MINUTE: i64 = 60_000;
const OLDER_THAN: &str = "--older-than";
const CAPTURES: &str = "SELECT i.id, i.scope, i.type, i.title, i.file, f.body, sf.mtime AS mtimeMs
       FROM items i
       LEFT JOIN items_fts f ON f.rowid = i.fts_rowid
       LEFT JOIN source_files sf ON sf.relpath = i.file AND sf.scope = i.scope
       WHERE i.store = 'inbox' AND i.archived = 0";

static AGE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(\d+(?:\.\d+)?)\s*([dhDH])?$"));
static STAMP: LazyLock<Regex> = LazyLock::new(|| regex(r"(\d{4}-\d{2}-\d{2})(?:-(\d{2})(\d{2}))?"));
/// The `(type)` a capture starts with.
pub(super) static TYPE: LazyLock<Regex> = LazyLock::new(|| regex(r"^\([A-Za-z][\w-]*\)\s*"));

fn age(text: Option<&str>) -> Result<f64, Stop> {
    let wrong = || Stop::message(format!("q inbox: --older-than wants a duration like 3d or 12h, got '{}'.", text.unwrap_or("undefined")));
    let found = AGE.captures(trim(text.unwrap_or_default())).ok_or_else(wrong)?;
    let count: f64 = found[1].parse().map_err(|_| wrong())?;
    let in_hours = found.get(2).is_some_and(|unit| unit.as_str().eq_ignore_ascii_case("h"));
    Ok(if in_hours { count / HOURS_A_DAY } else { count })
}

/// The scope word and the least age in days.
fn read(args: &[String]) -> Result<(Option<&str>, f64), Stop> {
    let (mut scope, mut least) = (None, 0.0);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == OLDER_THAN {
            least = age(args.next().map(String::as_str))?;
        } else if let Some(given) = arg.strip_prefix(OLDER_THAN).and_then(|rest| rest.strip_prefix('=')).filter(|given| !given.is_empty()) {
            least = age(Some(given))?;
        } else {
            scope = scope.or(Some(arg.as_str()));
        }
    }
    Ok((scope, least))
}

/// The days since a capture: from the date its file is named by, else from the file's own time.
fn days_old(file: &str, mtime_ms: Option<f64>, now_ms: i64) -> Option<f64> {
    let at = match STAMP.captures(file) {
        Some(found) => {
            let part = |at: usize| found.get(at).and_then(|part| part.as_str().parse::<i64>().ok()).unwrap_or(0);
            (utc_day(&found[1])? * MS_PER_DAY + part(2) * MS_PER_HOUR + part(3) * MS_PER_MINUTE) as f64
        }
        None => mtime_ms?,
    };
    Some(((now_ms as f64 - at) / MS_PER_DAY as f64).max(0.0))
}

fn label(days: Option<f64>) -> String {
    match days {
        None => "?".to_string(),
        Some(days) if days < 1.0 => format!("{}h", (days * HOURS_A_DAY).floor()),
        Some(days) => format!("{}d", days.floor()),
    }
}

/// A capture without a title is named by its first line.
fn title(capture: &Record) -> String {
    let title = text_of(capture, "title");
    if !title.is_empty() {
        return title.to_string();
    }
    let first = text_of(capture, "body").split('\n').find(|line| !trim(line).is_empty()).unwrap_or_default();
    clip(&TYPE.replace(first, ""), GIST_UNITS)
}

/// The store folder of each id key. The caller's project keeps its key against a registered one that has the same.
fn folders(asked: &Asked) -> HashMap<String, String> {
    let near = join(&[asked.root.as_str(), ".ai"]);
    let mut folders = HashMap::new();
    for dir in std::iter::once(near).chain(stores(&asked.ctx.env, &asked.ctx.kit_root)) {
        let key = read_id_config(Path::new(&dir)).key;
        folders.entry(key).or_insert(dir);
    }
    folders.remove("");
    folders
}

/// The captures at least `least` days old, or as old as the command line says.
pub fn inbox(asked: &Asked, least: Option<f64>, now_ms: i64) -> Result<Value, Stop> {
    let (scope, given) = read(asked.args)?;
    let least = least.unwrap_or(given);
    let scope = asked.scope(scope);
    let folders = folders(asked);
    let captures = if scope.is_empty() { asked.select(CAPTURES, &[])? } else { asked.select(&format!("{CAPTURES} AND i.scope = ?"), &[&scope])? };
    let mut aged: Vec<(Option<f64>, Record)> = captures
        .into_iter()
        .map(|capture| (days_old(text_of(&capture, "file"), capture.get("mtimeMs").and_then(Value::as_f64), now_ms), capture))
        .filter(|(days, _)| least == 0.0 || days.is_some_and(|days| days >= least))
        .collect();
    let rank = |days: &Option<f64>| days.unwrap_or(-1.0);
    aged.sort_by(|(a, one), (b, other)| rank(b).total_cmp(&rank(a)).then_with(|| locale_compare(text_of(one, "file"), text_of(other, "file"))));
    let row = |(days, capture): &(Option<f64>, Record)| {
        let (scope, file) = (text_of(capture, "scope"), text_of(capture, "file"));
        let folder = folders.get(scope).map_or("", String::as_str);
        json!({ "id": capture["id"], "age": label(*days), "scope": scope, "type": text_of(capture, "type"), "title": title(capture), "path": join(&[folder, file]) })
    };
    Ok(Value::Array(aged.iter().map(row).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_is_read_and_told_in_days_or_hours() {
        assert_eq!((age(Some("3d")), age(Some("12H")), age(Some(" 2 "))), (Ok(3.0), Ok(0.5), Ok(2.0)));
        assert!(age(None).is_err() && age(Some("soon")).is_err());
        let now = (utc_day("2026-01-10").unwrap() * MS_PER_DAY) + 6 * MS_PER_HOUR;
        let told = |file: &str, mtime: Option<f64>| label(days_old(file, mtime, now));
        assert_eq!([told("2026-01-08-a.md", None), told("2026-01-10-0330-a.md", None), told("a.md", None), told("2026-02-01.md", None)], ["2d", "2h", "?", "0h"]);
        assert_eq!(told("a.md", Some((now - MS_PER_DAY) as f64)), "1d");
    }
}
