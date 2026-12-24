//! A project's declaration of files an agent must never write (hooks/lib/write-policy.mjs):
//! `write_policy: forbidden: - glob: ... reason: ...` in `.ai/config.yml`.

use regex::RegexBuilder;

use crate::config::read_ai_checked;
use crate::exclusions::{glob_to_regexp, true_forms, FOLDS_CASE};
use crate::js::{pattern, DOT};

#[derive(Clone, Debug, PartialEq)]
pub struct Forbidden {
    pub glob: String,
    pub reason: String,
}

const UNREADABLE: &str = "the write policy in .ai/config.yml cannot be read, so every write is refused until it can";

/// The forbidden entries; empty for no config or a malformed block. A config that cannot be read forbids everything.
pub fn load_write_policy(root: &str) -> Vec<Forbidden> {
    let text = match read_ai_checked(root, "config.yml") {
        Ok(Some(text)) => text,
        Ok(None) => return Vec::new(),
        Err(_) => return vec![Forbidden { glob: "**".into(), reason: UNREADABLE.into() }],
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

/// The first entry whose glob matches the repo-relative path under any of its names: as given, with `..` collapsed, by
/// real path, and in any letter case where the filesystem ignores it.
pub fn forbidden_by<'a>(entries: &'a [Forbidden], root: &str, rel: &str) -> Option<&'a Forbidden> {
    let mut names = vec![rel.to_string()];
    names.extend(true_forms(root, rel));
    entries.iter().find(|e| {
        glob_to_regexp(&e.glob)
            .and_then(|re| RegexBuilder::new(re.as_str()).case_insensitive(FOLDS_CASE).build().ok())
            .is_some_and(|re| names.iter().any(|name| re.is_match(name)))
    })
}
