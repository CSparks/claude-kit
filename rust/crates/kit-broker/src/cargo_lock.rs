//! A Cargo.lock as a package graph, read without cargo (scripts/broker/cargo-lock.mjs).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockPackage {
    /// No `source`: a workspace member or path dependency.
    pub local: bool,
    pub deps: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    names: Vec<String>,
    packages: HashMap<String, LockPackage>,
}

impl Lock {
    pub fn get(&self, name: &str) -> Option<&LockPackage> {
        self.packages.get(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.packages.contains_key(name)
    }

    /// Package names in the order the file first names them.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
}

const SPACE: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

fn pattern(source: &str) -> Regex {
    Regex::new(&source.replace("SPACE", SPACE)).expect("fixed pattern")
}

static BLOCK: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?mR)^\[\[package\]\]SPACE*$"));
static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?mR)^name = "([^"]+)""#));
static DEPENDENCIES: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?mR)^dependencies = \[([^\]]*)\]"));
static SOURCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?mR)^source = "));
static DEP: LazyLock<Regex> = LazyLock::new(|| {
    let not_space = SPACE.replacen('[', r#"[^""#, 1);
    pattern(&format!(r#""({not_space}+)(?:SPACE[^"]*)?""#))
});

fn parse(text: &str) -> Lock {
    let mut lock = Lock::default();
    for block in BLOCK.split(text).skip(1) {
        let Some(name) = NAME.captures(block).map(|found| found[1].to_string()) else { continue };
        let listed = DEPENDENCIES.captures(block).map_or(String::new(), |found| found[1].to_string());
        let package = LockPackage {
            local: !SOURCE.is_match(block),
            deps: DEP.captures_iter(&listed).map(|found| found[1].to_string()).collect(),
        };
        if lock.packages.insert(name.clone(), package).is_none() {
            lock.names.push(name);
        }
    }
    lock
}

/// `Ok(None)` when the file is absent; `Err` when it is there and cannot be read.
pub fn read_lock(file: &str) -> Result<Option<Lock>, String> {
    if !std::path::Path::new(file).exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(file).map_err(|error| format!("{file}: {error}"))?;
    Ok(Some(parse(&String::from_utf8_lossy(&bytes))))
}

/// Every package that depends, directly or not, on one of `names`, the names first.
pub fn dependents_of<S: AsRef<str>>(lock: &Lock, names: &[S]) -> Vec<String> {
    let mut reverse: HashMap<&str, Vec<&str>> = HashMap::new();
    for name in lock.names() {
        for dep in &lock.packages[name].deps {
            reverse.entry(dep).or_default().push(name);
        }
    }
    let mut seen = HashSet::new();
    let mut order: Vec<String> = names.iter().map(|name| name.as_ref().to_string()).filter(|name| seen.insert(name.clone())).collect();
    let mut at = 0;
    while at < order.len() {
        for up in reverse.get(order[at].as_str()).into_iter().flatten() {
            if seen.insert(up.to_string()) {
                order.push(up.to_string());
            }
        }
        at += 1;
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    const LOCK: &str = "[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"lib\",\n \"serde 1.0.0 (registry)\",\n]\n\n[[package]]\nname = \"lib\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nsource = \"registry\"\n";

    #[test]
    fn a_lock_reads_as_a_graph_with_either_line_ending() {
        let dir = Scratch::new("cargo-lock");
        for text in [LOCK.to_string(), LOCK.replace('\n', "\r\n")] {
            let lock = read_lock(&dir.write("Cargo.lock", &text)).expect("read").expect("present");
            assert_eq!(lock.names().collect::<Vec<_>>(), ["app", "lib", "serde"]);
            assert_eq!(lock.get("app").expect("app").deps, ["lib", "serde"]);
            assert!(lock.get("lib").expect("lib").local);
            assert!(!lock.get("serde").expect("serde").local);
            assert_eq!(dependents_of(&lock, &["lib"]), ["lib", "app"]);
        }
    }

    #[test]
    fn a_missing_file_is_none() {
        let dir = Scratch::new("cargo-lock-none");
        assert_eq!(read_lock(&dir.path("Cargo.lock")), Ok(None));
    }
}
