//! `t config get|set`: one key of a project's `.ai/config.yml` (scripts/config-edit.mjs). Only the lines of that key change,
//! so comments and order stay. The edited text is read back, and by the broker too when the key is its own, before it is
//! written: a refusal leaves the file as it was.

use kit_base::jspath::{self, Style};
use kit_base::jstext::{is_space, to_json, trim};
use kit_broker::config::normalize_broker;
use kit_broker::config_schema::{coerce, number_value};
use kit_broker::config_yaml::{parse_yaml, strip_comment};
use serde_json::{json, Value};

use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::{usage, Done, Stop, Task};

const STEP: usize = 2;
const BROKER: &str = "broker";

/// Where a key is, or belongs.
enum Place {
    /// Its line, how far that is indented, and the end of what is below it.
    At { line: usize, indent: usize, end: usize },
    /// The first `held` parts of the key are there; the next one goes in before `line`.
    Missing { held: usize, line: usize, indent: usize },
}

fn is_filled(line: &str) -> bool {
    !trim(&strip_comment(line)).is_empty()
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn is_item(line: &str) -> bool {
    trim(line).starts_with("- ")
}

/// True for the line of `name`, indented this far.
fn is_key(line: &str, indent: usize, name: &str) -> bool {
    let after = line.get(indent..).filter(|_| indent_of(line) == indent).and_then(|rest| rest.strip_prefix(name)).and_then(|rest| rest.strip_prefix(':'));
    after.is_some_and(|rest| rest.is_empty() || rest.starts_with(is_space))
}

fn scalar(value: &Value) -> Result<String, String> {
    let Some(text) = value.as_str() else { return Ok(to_json(value)) };
    let is_plain = pattern!(r"^[A-Za-z0-9_./][A-Za-z0-9_./-]*$").is_match(text) && !pattern!(r"(?i)^(?:true|false|null|~|-?\d+(?:\.\d+)?|-?\.\d+)$").is_match(text);
    let (single, double) = (!text.contains('\''), !text.contains('"'));
    match () {
        () if is_plain => Ok(text.to_string()),
        () if single && (text.contains('\\') || !double) => Ok(format!("'{text}'")),
        () if double => Ok(format!("\"{text}\"")),
        () => Err(format!("a value holding both quote kinds cannot be written (got {text})")),
    }
}

fn written(value: &Value) -> Result<String, String> {
    match value.as_array() {
        Some(items) => Ok(format!("[{}]", items.iter().map(scalar).collect::<Result<Vec<_>, _>>()?.join(", "))),
        None => scalar(value),
    }
}

fn plain(word: &String) -> Value {
    match word.as_str() {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        digits if pattern!(r"^-?\d+$").is_match(digits) => digits.parse().map_or_else(|_| Value::from(digits), number_value),
        text => Value::from(text),
    }
}

fn value_of(key: &[&str], words: &[String]) -> Result<Value, String> {
    match (key, words) {
        (_, []) => Err("t config set: a value is required".to_string()),
        ([BROKER, rest @ ..], _) => coerce(&rest.join("."), words),
        (_, [word]) => Ok(plain(word)),
        _ => Ok(words.iter().map(plain).collect()),
    }
}

fn dig<'a>(doc: &'a Value, key: &[&str]) -> Option<&'a Value> {
    key.iter().try_fold(doc, |node, part| match node {
        Value::Array(items) => items.get(part.parse::<usize>().ok()?),
        _ => node.get(part),
    })
}

/// The first line after `at` that is no deeper than it.
fn block_end(lines: &[String], at: usize, indent: usize, limit: usize) -> usize {
    (at + 1..limit).find(|&line| is_filled(&lines[line]) && indent_of(&lines[line]) <= indent).unwrap_or(limit)
}

/// One past the last line with content among these.
fn filled_end(lines: &[String], from: usize, to: usize) -> usize {
    (from..to).rev().find(|&line| is_filled(&lines[line])).map_or(from, |line| line + 1)
}

fn locate(lines: &[String], key: &[&str], name: &str) -> Result<Place, String> {
    let (mut start, mut end, mut next) = (0, lines.len(), 0);
    let mut place = Place::Missing { held: 0, line: 0, indent: 0 };
    for (held, part) in key.iter().enumerate() {
        let first = lines[start..end].iter().find(|line| is_filled(line));
        let indent = first.map_or(next, |line| indent_of(line));
        if first.is_some_and(|line| is_item(line)) {
            return Err(format!("t config: {} is a list, not a map holding {part}", key[..held].join(".")));
        }
        let Some(line) = (start..end).find(|&line| is_key(&lines[line], indent, part)) else {
            return Ok(Place::Missing { held, line: filled_end(lines, start, end), indent });
        };
        let below = block_end(lines, line, indent, end);
        place = Place::At { line, indent, end: below };
        let is_last = held + 1 == key.len();
        if !is_last && !trim(&strip_comment(&lines[line])[indent + part.len() + 1..]).is_empty() {
            return Err(format!("t config: {} holds an inline value in {name}; edit it by hand", key[..=held].join(".")));
        }
        (start, end, next) = (line + 1, below, indent + STEP);
    }
    Ok(place)
}

/// The lines with the key set. A block list it held goes, a comment on its line stays.
fn edited(lines: &[String], key: &[&str], value: &Value, name: &str) -> Result<Vec<String>, String> {
    let mut out = lines.to_vec();
    let value = written(value)?;
    match locate(lines, key, name)? {
        Place::Missing { held, line, indent } => {
            let parts = &key[held..];
            let added = parts.iter().enumerate().map(|(deep, part)| {
                let value = if deep + 1 == parts.len() { format!(" {value}") } else { String::new() };
                format!("{}{part}:{value}", " ".repeat(indent + deep * STEP))
            });
            out.splice(line..line, added);
        }
        Place::At { line, indent, end } => {
            let below = filled_end(lines, line + 1, end);
            if lines[line + 1..below].iter().any(|line| is_filled(line) && !is_item(line)) {
                return Err(format!("t config: {name} is a map; set one of its keys"));
            }
            let held = strip_comment(&lines[line]);
            let note = &lines[line][held.len()..];
            let gap = &held[held.trim_end_matches(is_space).len()..];
            let note = if note.is_empty() { String::new() } else { format!("{gap}{note}") };
            out.splice(line..below, [format!("{}{}: {value}{note}", " ".repeat(indent), key[key.len() - 1])]);
        }
    }
    Ok(out)
}

/// The text of a file with the key set to the value.
fn with_key(text: &str, key: &[&str], value: &Value, name: &str) -> Result<String, String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect();
    let ends = lines.last().is_some_and(String::is_empty);
    if ends {
        lines.pop();
    }
    Ok(format!("{}{}", edited(&lines, key, value, name)?.join(eol), if ends { eol } else { "" }))
}

fn shown(value: Option<&Value>) -> String {
    match value {
        None => "(unset)".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => to_json(value),
    }
}

/// Sets the key and returns what to print of it.
fn set(task: &Task, name: &str, key: &[&str], words: &[String]) -> Result<String, String> {
    let value = value_of(key, words)?;
    let (path, text) = file_of(task)?;
    let next = with_key(&text, key, &value, name)?;
    let doc = parse_yaml(&next);
    let (read_back, wanted) = (dig(&doc, key).map_or_else(|| "undefined".to_string(), to_json), to_json(&value));
    if read_back != wanted {
        return Err(format!("t config: {name} read back as {read_back}, not {wanted}; {path} is unchanged"));
    }
    if key[0] == BROKER {
        normalize_broker(&task.root, doc.get(BROKER).unwrap_or(&json!({})), &task.call.env)?;
    }
    if next == text {
        return Ok(format!("already {}", shown(Some(&value))));
    }
    write(task.call, &path, &next)?;
    Ok(format!("{} -> {}", shown(dig(&parse_yaml(&text), key)), shown(Some(&value))))
}

fn file_of(task: &Task) -> Result<(String, String), String> {
    let path = jspath::join(Style::native(), &[&task.ai(), "config.yml"]);
    let text = read(&path).map_err(|_| format!("t config: no {path} to edit"))?;
    Ok((path, text))
}

pub fn config(task: &mut Task) -> Done {
    let (action, name) = (task.word(0).to_string(), task.word(1).to_string());
    if !["get", "set"].contains(&action.as_str()) || name.is_empty() {
        return Err(Stop::misused(usage::CONFIG));
    }
    let key: Vec<&str> = name.split('.').filter(|part| !part.is_empty()).collect();
    let said = if key.is_empty() {
        Err("t config: a dotted key is required, e.g. broker.affected.conformance".to_string())
    } else if action == "get" {
        file_of(task).map(|(_, text)| shown(dig(&parse_yaml(&text), &key)))
    } else {
        set(task, &name, &key, &task.rest[2..])
    };
    task.say(format!("config: {name}: {}", said.map_err(Stop::failed)?));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str, name: &str, value: Value) -> Result<String, String> {
        with_key(text, &name.split('.').collect::<Vec<_>>(), &value, name)
    }

    #[test]
    fn only_the_lines_of_the_key_change() {
        let text = "# top\nids:\n  key: ZZ # its own\n\nbroker:\n  suite:\n    - a\n    - b\n\n  # last\nother: 1\n";
        assert_eq!(set(text, "ids.key", json!("YY")).unwrap(), text.replace("ZZ #", "YY #"));
        assert_eq!(set(text, "broker.suite", json!(["c", "d e"])).unwrap(), text.replace("suite:\n    - a\n    - b\n", "suite: [c, \"d e\"]\n"));
        assert_eq!(set(text, "broker.affected.match", json!("word")).unwrap(), text.replace("    - b\n", "    - b\n  affected:\n    match: word\n"));
        assert_eq!(set(text, "new.key", json!("true")).unwrap(), format!("{text}new:\n  key: \"true\"\n"));
        assert_eq!(set("a: 1\r\nb: 2\r\n", "a", json!(3)).unwrap(), "a: 3\r\nb: 2\r\n");
        assert_eq!(set("", "a", json!(3)).unwrap(), "a: 3\n");
    }

    #[test]
    fn what_cannot_be_set_is_refused() {
        for (text, name, value, said) in [
            ("a:\n  b: 1\n", "a", json!(1), "a is a map; set one of its keys"),
            ("a:\n  - b\n", "a.b", json!(1), "a is a list, not a map holding b"),
            ("a: { b: 1 }\n", "a.b", json!(1), "a holds an inline value in a.b; edit it by hand"),
            ("a: 1\n", "a", json!("it's \"so\""), "both quote kinds"),
        ] {
            assert!(set(text, name, value).is_err_and(|why| why.contains(said)), "{name}");
        }
    }
}
