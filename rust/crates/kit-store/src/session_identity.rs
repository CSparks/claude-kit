//! Which session produced an item, and under which topic (hooks/lib/session-identity.mjs): `<aiDir>/.session`.

use std::path::Path;

use serde_json::Value;

use crate::js::{self, pattern};

pub const SESSION_FILE: &str = ".session";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    pub session: String,
    pub topic: String,
    pub updated: String,
}

/// The fields a write changes; None keeps the stored one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch<'a> {
    pub session: Option<&'a str>,
    pub topic: Option<&'a str>,
}

pub fn session_file(ai_dir: &str) -> String {
    kit_base::jspath::join(kit_base::jspath::Style::native(), &[ai_dir, SESSION_FILE])
}

/// `String(value || '')` for what the file may hold.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => n.to_string(),
        Some(Value::Bool(true)) => "true".into(),
        _ => String::new(),
    }
}

pub fn read_identity(ai_dir: &str) -> Identity {
    let parsed = std::fs::read(session_file(ai_dir)).ok().and_then(|b| serde_json::from_str::<Value>(&String::from_utf8_lossy(&b)).ok());
    let Some(r) = parsed else {
        return Identity::default();
    };
    Identity { session: text(r.get("session")), topic: text(r.get("topic")), updated: text(r.get("updated")) }
}

/// Merges `patch` over the stored identity and writes it back. A new session drops the topic unless the call sets one.
pub fn write_identity(ai_dir: &str, patch: Patch, now_ms: i64) -> Identity {
    let current = read_identity(ai_dir);
    let changed = patch.session.is_some_and(|s| !s.is_empty() && s != current.session);
    let next = Identity {
        session: patch.session.map_or(current.session, str::to_string),
        topic: match patch.topic {
            Some(topic) => topic.to_string(),
            None if changed => String::new(),
            None => current.topic,
        },
        updated: js::iso_string(now_ms),
    };
    let body = format!(
        "{{\n  \"session\": {},\n  \"topic\": {},\n  \"updated\": {}\n}}\n",
        Value::from(next.session.as_str()),
        Value::from(next.topic.as_str()),
        Value::from(next.updated.as_str()),
    );
    // The identity is a convenience, never a blocker.
    let _ = std::fs::create_dir_all(Path::new(ai_dir)).and_then(|()| std::fs::write(session_file(ai_dir), body));
    next
}

/// A lowercase slug of alphanumerics and dashes.
pub fn normalize_topic(text: &str) -> String {
    let lower = text.to_lowercase();
    let slug = pattern!(r"[^a-z0-9]+").replace_all(&lower, "-");
    let slug = slug.strip_prefix('-').unwrap_or(&slug);
    slug.strip_suffix('-').unwrap_or(slug).to_string()
}

/// The trailing `key: value` block an item carries.
pub fn identity_block(topic: &str, session: &str) -> String {
    let mut lines = Vec::new();
    if !topic.is_empty() {
        lines.push(format!("topic: {topic}"));
    }
    if !session.is_empty() {
        lines.push(format!("session: {session}"));
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", lines.join("\n"))
    }
}
