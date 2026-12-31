//! `q value <file> <path> [--limit N]`: the value a path names in a JSON file, or in each line of a JSONL file. A path is the
//! names on the way with dots between them, `[0]` for an item, `[-1]` for the last, `[*]` for each item and `["a.b"]` for a
//! name that holds a dot; `.` is the whole.

use std::rc::Rc;

use kit_store::js::number;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::lines::{from_disk, refused_by_room, Lacking};
use crate::row::Row;
use crate::text::first_units;

const DEFAULT_ROWS: f64 = 200.0;
const MAX_VALUE_UNITS: usize = 2000;
const WHOLE: &str = ".";
const USAGE: &str = "usage: q value <file.json | file.jsonl> <path, as dispatch.jobs[0].model> [--limit N]";

#[derive(Debug, PartialEq)]
enum Step {
    Name(String),
    Item(i64),
    Each,
}

/// The step a bracket at the start of `text` holds, and the text after it.
fn bracket(text: &str) -> Option<(Step, &str)> {
    let inner = text.strip_prefix('[')?;
    if inner.starts_with('"') {
        let mut names = serde_json::Deserializer::from_str(inner).into_iter::<String>();
        let name = names.next()?.ok()?;
        return Some((Step::Name(name), inner[names.byte_offset()..].strip_prefix(']')?));
    }
    let (inside, rest) = inner.split_once(']')?;
    let step = if inside == "*" { Step::Each } else { Step::Item(inside.parse().ok()?) };
    Some((step, rest))
}

fn steps(path: &str) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut rest = if path == WHOLE { "" } else { path };
    while !rest.is_empty() {
        if rest.starts_with('[') {
            let (step, after) = bracket(rest)?;
            steps.push(step);
            rest = after;
            continue;
        }
        let named = if steps.is_empty() { rest } else { rest.strip_prefix('.')? };
        let end = named.find(['.', '[']).unwrap_or(named.len());
        let (name, after) = named.split_at(end);
        if name.is_empty() {
            return None;
        }
        steps.push(Step::Name(name.to_string()));
        rest = after;
    }
    Some(steps)
}

/// The values at `steps`, none where the way ends early.
fn at<'a>(value: &'a Value, steps: &[Step]) -> Vec<&'a Value> {
    steps.iter().fold(vec![value], |values, step| {
        values
            .into_iter()
            .flat_map(|value| match (step, value) {
                (Step::Each, Value::Array(items)) => items.iter().collect(),
                (Step::Each, Value::Object(members)) => members.values().collect(),
                (Step::Name(name), _) => value.get(name).into_iter().collect::<Vec<_>>(),
                (Step::Item(at), Value::Array(items)) => {
                    let at = if *at < 0 { items.len().checked_sub(at.unsigned_abs() as usize) } else { usize::try_from(*at).ok() };
                    at.and_then(|at| items.get(at)).into_iter().collect()
                }
                _ => Vec::new(),
            })
            .collect()
    })
}

/// A text as it reads, anything else as JSON on one line.
fn shown(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_string);
    first_units(&text, MAX_VALUE_UNITS)
}

fn found(name: &str, text: &str, path: &str, steps: &[Step], limit: f64) -> Vec<Row> {
    let mut notes = Vec::new();
    let mut rows: Vec<Row> = match serde_json::from_str::<Value>(text) {
        Ok(whole) => at(&whole, steps).into_iter().map(|value| Row::hit(name, shown(value))).collect(),
        // Several values in one file are one a line.
        Err(fault) => {
            let lines: Vec<(usize, &str)> = text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()).collect();
            let read: Vec<(usize, Value)> = lines.iter().filter_map(|(at, line)| Some((at + 1, serde_json::from_str(line).ok()?))).collect();
            if read.is_empty() {
                return vec![Row::note(format!("{name}: not JSON: {fault}"))];
            }
            let unread = lines.len() - read.len();
            if unread > 0 {
                notes.push(Row::note(format!("{name}: {unread} of {} lines are not JSON", lines.len())));
            }
            read.iter().flat_map(|(line, value)| at(value, steps).into_iter().map(move |value| Row::hit(format!("{name}:{line}"), shown(value)))).collect()
        }
    };
    if rows.is_empty() {
        notes.insert(0, Row::note(format!("{name}: nothing at {path}")));
    }
    let kept = if limit > 0.0 { rows.len().min(limit as usize) } else { rows.len() };
    if kept < rows.len() {
        notes.push(Row::note(format!("… {} more (--limit 0 for all)", rows.len() - kept)));
        rows.truncate(kept);
    }
    rows.extend(notes);
    rows
}

pub fn rows(ctx: &Rc<Ctx>, args: &[String]) -> Vec<Row> {
    let (mut words, mut limit, mut is_clean) = (Vec::new(), DEFAULT_ROWS, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--clean-room" => is_clean = true,
            "--limit" => match rest.next() {
                Some(value) => limit = number(value),
                None => return vec![Row::note("q value: --limit needs a value")],
            },
            _ if arg.starts_with("--") => return vec![Row::note(format!("q value does not take {arg}. {USAGE}"))],
            _ => words.push(arg.as_str()),
        }
    }
    let [file, path] = words[..] else { return vec![Row::note(USAGE)] };
    let Some(steps) = steps(path) else { return vec![Row::note(format!("q value: '{path}' is no path. {USAGE}"))] };
    let local = match ctx.local(".", file) {
        Ok(local) => local,
        Err(why) => return vec![Row::note(format!("q value: {why}"))],
    };
    if let Some(refusal) = is_clean.then(|| refused_by_room(ctx, &local)).flatten() {
        return vec![refusal];
    }
    match from_disk(&local) {
        Ok(bytes) => found(file, String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}'), path, &steps, limit),
        Err(Lacking::Missing) => vec![Row::note(format!("{file}: not found"))],
        Err(Lacking::Fault(why)) => vec![Row::note(why)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str, path: &str, limit: f64) -> String {
        crate::row::printed(&found("f", text, path, &steps(path).unwrap(), limit), false)
    }

    const FILE: &str = r#"{"jobs":[{"model":"opus"},{"model":"sonnet","cost":2}],"a.b":{"on":true}}"#;

    #[test]
    fn a_path_names_one_value_or_each() {
        let values = |path: &str| -> Vec<String> {
            let file = serde_json::from_str(FILE).unwrap();
            at(&file, &steps(path).unwrap()).into_iter().map(shown).collect()
        };
        for (path, wanted) in [
            ("jobs[0].model", &["opus"][..]),
            ("jobs[-1]", &[r#"{"model":"sonnet","cost":2}"#]),
            ("jobs[*].model", &["opus", "sonnet"]),
            ("jobs[*].cost", &["2"]),
            (r#"["a.b"].on"#, &["true"]),
            ("jobs[2]", &[]),
            ("jobs[-3]", &[]),
            ("jobs.model", &[]),
        ] {
            let given: Vec<Value> = values(path).iter().map(|text| serde_json::from_str(text).unwrap_or_else(|_| Value::from(text.as_str()))).collect();
            let wanted: Vec<Value> = wanted.iter().map(|text| serde_json::from_str(text).unwrap_or_else(|_| Value::from(*text))).collect();
            assert_eq!(given, wanted, "{path}");
        }
        assert_eq!(values(".").len(), 1);
    }

    #[test]
    fn a_text_that_is_no_path_is_told_from_one_that_finds_nothing() {
        for path in ["a..b", ".a", "a.", "a[", "a[x]", "a[0]b", r#"["a]"#] {
            assert_eq!(steps(path), None, "{path}");
        }
        assert!(told(FILE, "none", 0.0).contains("f: nothing at none"));
    }

    #[test]
    fn each_line_of_a_jsonl_file_is_asked() {
        let text = "{\"id\":\"a\"}\n\n{\"id\":\"b\"}\nbroken\n{\"no\":1}\n";
        let said = told(text, "id", 0.0);
        assert!(said.contains("f:1  a\n") && said.contains("f:3  b\n") && said.contains("1 of 4 lines are not JSON"), "{said}");
        let said = told(text, "id", 1.0);
        assert!(!said.contains("f:3") && said.contains("… 1 more (--limit 0 for all)"), "{said}");
        assert!(told("broken", "id", 0.0).contains("f: not JSON"));
    }
}
