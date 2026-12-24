//! The ignored part of a repo's working tree (hooks/lib/ignore-state.mjs). The snapshot serializes in the JavaScript's
//! key order, since turn state holds it.

use std::path::Path;

use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

const ENTRIES_MAX: usize = 5000;
const RULE_FILE: &str = ".gitignore";
const LIST_IGNORED: [&str; 5] = ["ls-files", "-z", "--others", "--ignored", "--exclude-standard"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IgnoreConfig {
    pub excludes: String,
    pub info: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub rules: Map<String, Value>,
    pub config: IgnoreConfig,
    pub entries: Map<String, Value>,
    pub truncated: bool,
}

/// The ignore state now, its listing uncut.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    pub rules: Map<String, Value>,
    pub config: IgnoreConfig,
    pub listed: Vec<String>,
}

fn normalized(root: &str, path: &str, env: &Env) -> String {
    let full = jspath::resolve(Style::native(), root, &[path]);
    if env.is_windows() {
        jspath::slashed(&full).to_lowercase()
    } else {
        full
    }
}

fn sha(path: &str) -> String {
    std::fs::read(path).map_or_else(|_| String::new(), |bytes| Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect())
}

fn nul_lines(text: &str) -> Vec<String> {
    text.split('\0').filter(|l| !l.is_empty()).map(str::to_string).collect()
}

fn listing(head: &[&str], tail: &[&str], root: &str, env: &Env) -> Vec<String> {
    nul_lines(&git(&[head, tail].concat(), root, env))
}

/// The rule files git reads: the tracked and visible untracked ones by name, and those an ignore rule hides, found from
/// the ignored list. Listing every untracked file for them walks the whole build tree.
fn rule_files(root: &str, listed: &[String], env: &Env) -> Vec<String> {
    let named = ["--", RULE_FILE, "*/.gitignore"];
    let mut files = listing(&["ls-files", "-z", "--cached"], &named, root, env);
    files.extend(listing(&["ls-files", "-z", "--others", "--exclude-standard"], &named, root, env));
    files.extend(listed.iter().filter_map(|entry| {
        if entry.ends_with('/') {
            Some(format!("{entry}{RULE_FILE}"))
        } else {
            (entry == RULE_FILE || entry.ends_with("/.gitignore")).then(|| entry.clone())
        }
    }));
    let mut seen = std::collections::HashSet::new();
    files.retain(|rel| seen.insert(rel.clone()));
    files.iter().map(|rel| jspath::join(Style::native(), &[root, rel])).collect()
}

pub fn capture_ignore(root: &str, env: &Env) -> Capture {
    let listed = listing(&LIST_IGNORED, &["--directory"], root, env);
    let mut files = rule_files(root, &listed, env);
    let configured = jstext::trim(&git(&["config", "--type=path", "--get", "core.excludesFile"], root, env)).to_string();
    let excludes = if configured.is_empty() {
        let base = env.non_empty("XDG_CONFIG_HOME").map_or_else(|| jspath::join(Style::native(), &[&env.home_dir(), ".config"]), str::to_string);
        jspath::join(Style::native(), &[&base, "git", "ignore"])
    } else {
        configured
    };
    let info_path = jstext::trim(&git(&["rev-parse", "--git-path", "info/exclude"], root, env)).to_string();
    let info = if info_path.is_empty() { info_path } else { jspath::resolve(Style::native(), root, &[&info_path]) };
    files.push(excludes.clone());
    files.push(info.clone());
    let mut rules = Map::new();
    for file in files.iter().filter(|f| !f.is_empty()) {
        let full = jspath::resolve(Style::native(), root, &[file]);
        if Path::new(&full).exists() {
            rules.insert(normalized(root, file, env), sha(&full).into());
        }
    }
    let config = IgnoreConfig {
        excludes: normalized(root, &excludes, env),
        info: if info.is_empty() { info } else { normalized(root, &info, env) },
    };
    Capture { rules, config, listed }
}

pub fn ignore_snapshot(root: &str, env: &Env) -> Snapshot {
    let Capture { rules, config, listed } = capture_ignore(root, env);
    let entries = listed.iter().take(ENTRIES_MAX).map(|rel| (rel.clone(), Value::Bool(true))).collect();
    Snapshot { rules, config, entries, truncated: listed.len() > ENTRIES_MAX }
}

/// `isSourcePath` and `isGeneratedPath` of hooks/lib/source-path.mjs, which lives above this crate.
pub struct SourceTests<'a> {
    pub is_source: &'a dyn Fn(&str) -> bool,
    pub is_generated: &'a dyn Fn(&str) -> bool,
}

fn same_rules(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.len() == b.len() && a.iter().all(|(name, hash)| b.get(name) == Some(hash))
}

fn covered(before: &Snapshot, rel: &str) -> bool {
    let held = |key: &str| before.entries.get(key).is_some_and(|v| v.as_bool() != Some(false) && !v.is_null());
    !before.truncated && (held(rel) || rel.match_indices('/').any(|(i, _)| held(&rel[..=i])))
}

fn sources_in(root: &str, entry: &str, tests: &SourceTests, env: &Env) -> Vec<String> {
    let inside = if entry.ends_with('/') { listing(&LIST_IGNORED, &["--", entry], root, env) } else { vec![entry.to_string()] };
    inside.into_iter().filter(|rel| (tests.is_source)(rel)).collect()
}

/// Source files ignored now that the call may have hidden.
pub fn new_ignored_sources(root: &str, before: &Snapshot, current: &Capture, tests: &SourceTests, env: &Env) -> Vec<String> {
    if same_rules(&before.rules, &current.rules) && before.config.excludes == current.config.excludes && before.config.info == current.config.info {
        return Vec::new();
    }
    current
        .listed
        .iter()
        .filter(|rel| !covered(before, rel) && !(tests.is_generated)(rel))
        .flat_map(|entry| sources_in(root, entry, tests, env))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(entries: &[&str], truncated: bool) -> Snapshot {
        Snapshot { entries: entries.iter().map(|e| (e.to_string(), Value::Bool(true))).collect(), truncated, ..Snapshot::default() }
    }

    #[test]
    fn a_path_is_covered_by_itself_or_a_collapsed_folder_of_an_uncut_listing() {
        assert!(covered(&snapshot(&["a/b.rs"], false), "a/b.rs"));
        assert!(covered(&snapshot(&["a/"], false), "a/b/c.rs"));
        assert!(!covered(&snapshot(&["a/"], true), "a/b.rs"));
        assert!(!covered(&snapshot(&["a/b/"], false), "a/c.rs"));
    }

    #[test]
    fn unchanged_rules_list_nothing_and_a_changed_rule_lists_the_new_sources() {
        let tests = SourceTests { is_source: &|p| p.ends_with(".rs"), is_generated: &|p| p.starts_with("target/") };
        let env = Env::empty(cfg!(windows));
        let before = snapshot(&["old.rs"], false);
        let mut now = Capture { listed: vec!["old.rs".into(), "new.rs".into(), "note.txt".into(), "target/x.rs".into()], ..Capture::default() };
        assert!(new_ignored_sources("/r", &before, &now, &tests, &env).is_empty());
        now.rules.insert("/r/.gitignore".into(), "h".into());
        assert_eq!(new_ignored_sources("/r", &before, &now, &tests, &env), ["new.rs"]);
    }
}
