//! The deferred tests as `broker status` lists them (`listDeferred` and `deferredLines` of scripts/broker/deferred.mjs).
//! Recording and re-running them is the daemon's.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::Value;

use crate::config::{broker_paths, repo_by_name, BrokerConfig};
use crate::js_value;
use crate::slots::git::rev_parse;

use super::diagnose::test_key;

const REASON_MAX: usize = 80;

fn text_of(value: Option<&Value>) -> String {
    value.map_or_else(|| "undefined".to_string(), js_value::string)
}

/// One entry per test: a test stored twice keeps its newest. `Err` for a file that holds no list, where the JavaScript
/// throws.
pub fn list_deferred(cfg: &BrokerConfig) -> Result<Vec<Value>, String> {
    let file = jspath::join(Style::native(), &[&broker_paths(cfg).home, "deferred.json"]);
    let parsed = std::fs::read(file).ok().and_then(|b| serde_json::from_str::<Value>(&String::from_utf8_lossy(&b)).ok());
    let Some(parsed) = parsed else { return Ok(Vec::new()) };
    let Value::Array(list) = parsed else { return Err("deferred.json holds no list".to_string()) };
    let same = |a: &Value, b: &Value| a.get("repo") == b.get("repo") && test_key(a) == test_key(b);
    Ok(list.iter().enumerate().filter(|(i, e)| !list[i + 1..].iter().any(|later| same(e, later))).map(|(_, e)| e.clone()).collect())
}

/// File text as one capped line, control characters taken as space.
pub(super) fn one_line(text: &str) -> String {
    let flat = text.split(|c: char| jstext::is_space(c) || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if flat.encode_utf16().count() <= REASON_MAX {
        return flat;
    }
    let head: Vec<u16> = flat.encode_utf16().take(REASON_MAX - 1).collect();
    format!("{}…", String::from_utf16_lossy(&head))
}

fn waits(cfg: &BrokerConfig, entry: &Value, env: &Env) -> Result<String, String> {
    let repo = entry.get("repo").and_then(Value::as_str).and_then(|name| repo_by_name(cfg, name));
    if let (Some(repo), true) = (repo, js_value::truthy(entry.get("head"))) {
        let now = rev_parse(&jspath::join(Style::native(), &[&cfg.root, &repo.path]), "HEAD", env);
        if entry.get("head").and_then(Value::as_str) != Some(now.as_str()) {
            return Ok("an idle queue (HEAD has moved since it was deferred; the re-run starts when no lane has work)".to_string());
        }
    }
    let dirty = entry.get("dirty").and_then(Value::as_array).ok_or("a deferred entry lists no dirty paths")?;
    Ok(if dirty.is_empty() { "a HEAD move".to_string() } else { format!("{} dirty path(s) to clean or a HEAD move", dirty.len()) })
}

/// A count, then one short line per deferred test.
pub fn deferred_lines(cfg: &BrokerConfig, env: &Env) -> Result<Vec<String>, String> {
    let list = list_deferred(cfg)?;
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let mut lines = vec![format!("deferred: {} foreign test(s) waiting; detail in deferred.json", list.len())];
    for e in &list {
        let line = format!(
            "  {} [{}] {} (job {}; waits on {})",
            text_of(e.get("test")),
            text_of(e.get("repo")),
            one_line(&text_of(e.get("reason"))),
            text_of(e.get("job")),
            waits(cfg, e, env)?
        );
        lines.push(line);
    }
    Ok(lines)
}
