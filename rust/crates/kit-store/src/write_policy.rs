//! A project's declaration of files an agent must never write (hooks/lib/write-policy.mjs):
//! `write_policy: forbidden: - glob: ... reason: ...` in `.ai/config.yml`.

use crate::config::read_ai;
use crate::exclusions::glob_to_regexp;
use crate::js::{pattern, DOT};

#[derive(Clone, Debug, PartialEq)]
pub struct Forbidden {
    pub glob: String,
    pub reason: String,
}

/// The forbidden entries; empty for an unreadable or malformed block.
pub fn load_write_policy(root: &str) -> Vec<Forbidden> {
    let Some(text) = read_ai(root, "config.yml") else {
        return Vec::new();
    };
    let block = pattern!(r"(?m)^write_policy:[ \t]*\r?\n((?:[ \t]+[^\n\r\x{2028}\x{2029}]*\r?\n?)*)");
    let Some(block) = block.captures(&text).and_then(|c| c.get(1)) else {
        return Vec::new();
    };
    let list = pattern!(r"(?m)^\s*forbidden:[ \t]*\r?\n((?:\s+[^\n\r\x{2028}\x{2029}]*\r?\n?)*)");
    let Some(list) = list.captures(block.as_str()).and_then(|c| c.get(1)) else {
        return Vec::new();
    };
    let glob = pattern!(&format!(r#"^\s*-\s*glob:\s*["']?({DOT}+?)["']?\s*$"#));
    let reason = pattern!(&format!(r#"^\s*reason:\s*["']?({DOT}+?)["']?\s*$"#));
    let mut entries: Vec<Forbidden> = Vec::new();
    for line in list.as_str().split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        if let Some(found) = glob.captures(line) {
            entries.push(Forbidden { glob: found[1].to_string(), reason: String::new() });
        } else if let (Some(found), Some(current)) = (reason.captures(line), entries.last_mut()) {
            current.reason = found[1].to_string();
        }
    }
    entries
}

/// The first entry whose glob matches the repo-relative path.
pub fn forbidden_by<'a>(entries: &'a [Forbidden], rel: &str) -> Option<&'a Forbidden> {
    entries.iter().find(|e| glob_to_regexp(&e.glob).is_some_and(|re| re.is_match(rel)))
}
