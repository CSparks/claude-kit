//! The cached form and the one-line report of a context breakdown (the second half of hooks/lib/context-breakdown.mjs).

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::mtime_ms;
use kit_base::{jstext, Env};
use serde_json::{Map, Value};

use super::context_breakdown::{context_breakdown, Avoidable, Breakdown, Collapse, TopResult};
use crate::tool_writes::hash_of;

const SHOWN_SOURCES: usize = 3;
const GARBAGE_MAJORITY: f64 = 0.5;
pub(super) const PERCENT: f64 = 100.0;
const TOKENS_PER_K: f64 = 1000.0;

fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl Breakdown {
    /// The JSON object the JavaScript caches, keys in its order.
    pub fn to_value(&self) -> Value {
        let shares: Map<String, Value> = self.shares.iter().map(|(s, t)| (s.clone(), Value::from(*t))).collect();
        let top = self.top.iter().map(|r| {
            object([("label", r.label.as_str().into()), ("tokens", r.tokens.into()), ("repeated", r.repeated.into()), ("source", r.source.as_str().into())])
        });
        let avoidable = self
            .avoidable
            .iter()
            .map(|r| object([("label", r.label.as_str().into()), ("tokens", r.tokens.into()), ("source", r.source.as_str().into())]));
        object([
            ("total", self.total.into()),
            ("shares", Value::Object(shares)),
            ("top", top.collect::<Vec<_>>().into()),
            ("garbage", self.garbage.into()),
            ("avoidable", avoidable.collect::<Vec<_>>().into()),
            ("avoidableTokens", self.avoidable_tokens.into()),
            ("hints", self.hints.clone().into()),
        ])
    }

    /// None for a cached `null` or a value of another shape.
    pub fn from_value(value: &Value) -> Option<Breakdown> {
        let number = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).map(|n| n as u64);
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let top = value.get("top")?.as_array()?.iter().map(|r| {
            Some(TopResult { label: text(r, "label")?, tokens: number(r, "tokens")?, repeated: number(r, "repeated")?, source: text(r, "source")? })
        });
        let avoidable = value.get("avoidable")?.as_array()?.iter().map(|r| Some(Avoidable { label: text(r, "label")?, tokens: number(r, "tokens")?, source: text(r, "source")? }));
        Some(Breakdown {
            total: number(value, "total")?,
            shares: value.get("shares")?.as_object()?.iter().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.0) as u64)).collect(),
            top: top.collect::<Option<_>>()?,
            garbage: value.get("garbage")?.as_f64()?,
            avoidable: avoidable.collect::<Option<_>>()?,
            avoidable_tokens: number(value, "avoidableTokens")?,
            hints: value.get("hints")?.as_array()?.iter().filter_map(|h| h.as_str().map(str::to_string)).collect(),
        })
    }
}

fn cache_dir(env: &Env) -> String {
    let base = env.non_empty("CLAUDE_KIT_TURN_STATE").map(str::to_string).unwrap_or_else(|| env.temp_dir());
    jspath::join(Style::native(), &[&base, "claude-kit-waste"])
}

/// Every transcript a roster can name: its tail of dispatches, live and ended.
const KEPT_TRANSCRIPTS: usize = 1024;

/// [`context_breakdown`] cached on disk by the transcript's path, size and mtime, and in this process while the
/// transcript stays the same.
pub fn waste_of(path: &str, env: &Env, collapse: Collapse) -> Option<Breakdown> {
    static KEPT: FileMemo<Breakdown> = FileMemo::holding(KEPT_TRANSCRIPTS);
    if path.is_empty() {
        return None;
    }
    KEPT.try_get(path, || stored_waste(path, env, collapse).ok_or(())).ok().map(|found| Breakdown::clone(&found))
}

fn stored_waste(path: &str, env: &Env, collapse: Collapse) -> Option<Breakdown> {
    let dir = cache_dir(env);
    let entry = fs::metadata(path).ok().map(|meta| {
        let key = format!("{}:{}", meta.len(), jstext::number_text(mtime_ms(&meta)));
        (key, jspath::join(Style::native(), &[&dir, &format!("{}.json", hash_of(path.as_bytes()))]))
    });
    if let Some((key, file)) = &entry {
        let cached: Option<Value> = fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        // A cached `null` may stand for a read that failed once, so it is measured again.
        let hit = cached.filter(|c| c.get("key").and_then(Value::as_str) == Some(key));
        if let Some(found) = hit.and_then(|c| c.get("result").and_then(Breakdown::from_value)) {
            return Some(found);
        }
    }
    let result = context_breakdown(path, env, collapse)?;
    if let Some((key, file)) = entry {
        let value = object([("key", key.into()), ("result", result.to_value())]);
        // The cache is best effort.
        let _ = fs::create_dir_all(&dir).and_then(|()| replace(&file, &jstext::to_json(&value)));
    }
    Some(result)
}

/// Writes a new, uniquely named file and renames it over `file`, so a reader never sees half of it.
fn replace(file: &str, body: &str) -> std::io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let temp = format!("{file}.{}.{}.tmp", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed));
    let written = fs::write(&temp, body).and_then(|()| fs::rename(&temp, file));
    if written.is_err() {
        // Nothing to report: the temp file may not exist.
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn an_unchanged_transcript_is_measured_once_in_a_process() {
        let dir = std::env::temp_dir().join(format!("kit-waste-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the temp folder is writable");
        let transcript = dir.join("agent.jsonl");
        fs::write(&transcript, "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"done\"}]}}\n").expect("a transcript");
        let settled = SystemTime::now() - Duration::from_secs(60);
        fs::File::options().write(true).open(&transcript).and_then(|file| file.set_modified(settled)).expect("an old transcript");
        let path = transcript.to_string_lossy().into_owned();
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_TURN_STATE", &dir.to_string_lossy());
        let collapse = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect::<Vec<_>>();
        let first = waste_of(&path, &env, &collapse).expect("measured");
        fs::remove_dir_all(cache_dir(&env)).expect("the first measure is stored");
        assert_eq!(waste_of(&path, &env, &collapse).map(|again| again.total), Some(first.total));
        assert!(!std::path::Path::new(&cache_dir(&env)).exists(), "the transcript was measured again");
        let _ = fs::remove_dir_all(&dir);
    }
}

pub(super) fn thousands(n: f64) -> String {
    format!("{}k", jstext::number_text((n / TOKENS_PER_K + 0.5).floor()))
}

fn percent(part: f64, whole: f64) -> String {
    format!("{}%", jstext::number_text((part / whole * PERCENT + 0.5).floor()))
}

/// The one-line composition report, empty when the transcript is unreadable.
pub fn breakdown_line(path: &str, context_tokens: Option<f64>, id: &str, env: &Env, collapse: Collapse) -> String {
    let Some(b) = waste_of(path, env, collapse) else {
        return String::new();
    };
    let total = b.total as f64;
    let mut by_size = b.shares.clone();
    by_size.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let sources: Vec<String> = by_size.iter().take(SHOWN_SOURCES).map(|(name, t)| format!("{} {name}", percent(*t as f64, total))).collect();
    let top: Vec<String> = b.top.iter().map(|r| format!("{} {}", r.label, thousands(r.tokens as f64))).collect();
    let verdict = if b.garbage > GARBAGE_MAJORITY {
        format!(" MOSTLY GARBAGE INPUT ({} bulk tool output); fix: {}", percent(b.garbage, 1.0), b.hints.join("; "))
    } else {
        b.hints.first().map(|hint| format!(" avoidable: {hint}")).unwrap_or_default()
    };
    let at = thousands(context_tokens.unwrap_or(total));
    format!("agent {id} at {at}: {}; top: {}.{verdict}", sources.join(", "), top.join("; "))
}
