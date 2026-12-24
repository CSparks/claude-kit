//! The YAML subset the broker config uses (the parser half of scripts/broker/config.mjs): nested maps, lists of
//! scalars, inline flow maps and lists, block maps in lists.

use kit_base::jstext;
use serde_json::{Map, Value};

struct Line {
    indent: usize,
    content: String,
}

/// The line without a comment: `#` outside quotes, at the start or after white space.
pub fn strip_comment(line: &str) -> String {
    let mut out = String::new();
    let (mut single, mut double) = (false, false);
    let mut previous = None;
    for c in line.chars() {
        if c == '\'' && !double {
            single = !single;
        } else if c == '"' && !single {
            double = !double;
        } else if c == '#' && !single && !double && previous.is_none_or(jstext::is_space) {
            break;
        }
        out.push(c);
        previous = Some(c);
    }
    out
}

/// `/^([^:]+):\s*(.*)$/`: the trimmed key and the rest.
fn key_value(text: &str) -> Option<(&str, &str)> {
    let (key, rest) = text.split_once(':')?;
    let rest = rest.trim_start_matches(jstext::is_space);
    let one_line = !rest.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    (!key.is_empty() && one_line).then(|| (jstext::trim(key), rest))
}

fn insert(map: &mut Map<String, Value>, key: &str, value: Value) {
    if key != "__proto__" {
        map.insert(key.to_string(), value);
    }
}

/// `-?\d+` as an integer, `-?\d*\.\d+` as a float.
fn numeric(text: &str) -> Option<Value> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let body = text.strip_prefix('-').unwrap_or(text);
    if digits(body) {
        return text.parse::<i64>().ok().map(Value::from).or_else(|| text.parse::<f64>().ok().map(Value::from));
    }
    let (whole, fraction) = body.split_once('.')?;
    ((whole.is_empty() || digits(whole)) && digits(fraction)).then(|| text.parse::<f64>().ok().map(Value::from)).flatten()
}

fn scalar(text: &str) -> Value {
    let t = jstext::trim(text);
    for quote in ['"', '\''] {
        if t.starts_with(quote) && t.ends_with(quote) {
            return Value::from(t.get(1..t.len() - 1).unwrap_or(""));
        }
    }
    match t {
        "" | "~" | "null" => Value::Null,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => numeric(t).unwrap_or_else(|| Value::from(t)),
    }
}

/// Split on commas outside quotes.
fn split_top(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut single, mut double) = (false, false);
    for c in text.chars() {
        if c == '\'' && !double {
            single = !single;
        } else if c == '"' && !single {
            double = !double;
        }
        if c == ',' && !single && !double {
            out.push(std::mem::take(&mut current));
            continue;
        }
        current.push(c);
    }
    if !jstext::trim(&current).is_empty() {
        out.push(current);
    }
    out
}

fn inside<'a>(text: &'a str, open: char, close: char) -> Option<&'a str> {
    text.strip_prefix(open)?.strip_suffix(close)
}

fn scalar_or_flow(text: &str) -> Value {
    let t = jstext::trim(text);
    if let Some(body) = inside(t, '{', '}') {
        let mut map = Map::new();
        for part in split_top(body) {
            if let Some((key, rest)) = key_value(&part) {
                insert(&mut map, key, scalar(rest));
            }
        }
        return Value::Object(map);
    }
    if let Some(body) = inside(t, '[', ']') {
        return Value::Array(split_top(body).iter().map(|part| scalar(part)).collect());
    }
    scalar(t)
}

fn opens_block_map(text: &str) -> bool {
    text.find([':', '{', '[']).is_some_and(|at| at > 0 && text[at..].starts_with(':'))
}

struct Parser {
    lines: Vec<Line>,
    at: usize,
}

impl Parser {
    fn line(&self) -> Option<&Line> {
        self.lines.get(self.at)
    }

    fn deeper(&self, indent: usize) -> bool {
        self.line().is_some_and(|l| l.indent > indent)
    }

    fn block_under(&mut self, indent: usize) -> Value {
        if !self.deeper(indent) {
            return Value::Null;
        }
        let base = self.lines[self.at].indent;
        if self.lines[self.at].content.starts_with("- ") { self.list(base) } else { self.map(base) }
    }

    fn map(&mut self, indent: usize) -> Value {
        let mut map = Map::new();
        while let Some(line) = self.line().filter(|l| l.indent == indent && !l.content.starts_with("- ")) {
            let content = line.content.clone();
            self.at += 1;
            let Some((key, rest)) = key_value(&content) else { continue };
            let value = if rest.is_empty() { self.block_under(indent) } else { scalar_or_flow(rest) };
            insert(&mut map, key, value);
        }
        Value::Object(map)
    }

    fn list(&mut self, indent: usize) -> Value {
        let mut items = Vec::new();
        while let Some(line) = self.line().filter(|l| l.indent == indent && l.content.starts_with("- ")) {
            let after = jstext::trim(&line.content[2..]).to_string();
            self.at += 1;
            items.push(if after.is_empty() {
                self.block_under(indent)
            } else if after.starts_with(['{', '[']) {
                scalar_or_flow(&after)
            } else if opens_block_map(&after) {
                self.block_map_item(indent, &after)
            } else {
                scalar(&after)
            });
        }
        Value::Array(items)
    }

    /// A `- key: value` item: deeper lines continue it.
    fn block_map_item(&mut self, dash: usize, first: &str) -> Value {
        let mut map = Map::new();
        let value_of = |rest: &str| if rest.is_empty() { Value::Null } else { scalar_or_flow(rest) };
        if let Some((key, rest)) = key_value(first) {
            insert(&mut map, key, value_of(rest));
        }
        while let Some(line) = self.line().filter(|l| l.indent > dash && !l.content.starts_with("- ")) {
            if let Some((key, rest)) = key_value(&line.content) {
                insert(&mut map, key, value_of(rest));
            }
            self.at += 1;
        }
        Value::Object(map)
    }
}

/// The document as a map; a text with no content is an empty one.
pub fn parse_yaml(text: &str) -> Value {
    let lines: Vec<Line> = text
        .split('\n')
        .filter_map(|raw| {
            let line = strip_comment(raw.strip_suffix('\r').unwrap_or(raw));
            let content = jstext::trim(&line);
            (!content.is_empty()).then(|| Line { indent: line.len() - line.trim_start_matches(' ').len(), content: content.to_string() })
        })
        .collect();
    let Some(indent) = lines.first().map(|l| l.indent) else { return Value::Object(Map::new()) };
    Parser { lines, at: 0 }.map(indent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_lists_and_flow_collections_parse() {
        let text = "broker:\n  target_dir: \"t # not\" # comment\n  poll_ms: 2000\n  ratio: -.5\n  empty:\n  verify_default: [ \"cargo test\", 'b,c' ]\n  repos:\n    - { name: a, path: ., submodule: true }\n    - name: b\n      pre_push: false\n    - plain\n";
        assert_eq!(
            parse_yaml(text),
            json!({ "broker": {
                "target_dir": "t # not", "poll_ms": 2000, "ratio": -0.5, "empty": null,
                "verify_default": ["cargo test", "b,c"],
                "repos": [{ "name": "a", "path": ".", "submodule": true }, { "name": "b", "pre_push": false }, "plain"],
            } })
        );
    }

    #[test]
    fn blank_and_list_only_documents_are_empty_maps() {
        assert_eq!(parse_yaml("\n# only\n"), json!({}));
        assert_eq!(parse_yaml("- a\n- b\n"), json!({}));
    }
}
