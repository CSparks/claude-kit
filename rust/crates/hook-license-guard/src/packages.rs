//! The package names an install command adds, read from its text.

use std::sync::LazyLock;

use kit_base::jstext::{self, SPACE_CLASS};
use regex::Regex;

/// pnpm options whose value is the next word, skipped after `pnpm install` and `pnpm i` so it is no package.
const PNPM_VALUE_OPTIONS: [&str; 7] = ["--filter", "-F", "--dir", "-C", "--prefix", "--store-dir", "--reporter"];

fn pattern(source: &str) -> Regex {
    let source = source.replace(r"\s", &format!("[{SPACE_CLASS}]")).replace(r"\b", r"(?-u:\b)");
    Regex::new(&source).expect("a fixed pattern")
}

static NPM_ADD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\bnpm\s+(?:install|i|add)\b|\byarn\s+add\b|\bpnpm\s+(?:add|(?P<pnpm_install>install|i))\b"));
static CARGO_ADD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bcargo\s+add\b"));
static SCOPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(@[^/]+/[^@]+)").expect("a fixed pattern"));

/// The parts of a command chain, split at `&&` and `;`.
fn segments(command: &str) -> impl Iterator<Item = &str> {
    command.split("&&").flat_map(|part| part.split(';')).map(jstext::trim).filter(|part| !part.is_empty())
}

/// What `npm install`, `npm i`, `npm add`, `yarn add`, `pnpm add`, `pnpm install` and `pnpm i` name, versions removed.
pub fn npm_packages(command: &str) -> Vec<String> {
    let mut found = Vec::new();
    for segment in segments(command) {
        let Some(verb) = NPM_ADD.captures(segment) else { continue };
        let whole = verb.get(0).expect("a match has its whole");
        let mut words = tokenize(&segment[whole.end()..]).into_iter();
        while let Some(word) = words.next() {
            if verb.name("pnpm_install").is_some() && PNPM_VALUE_OPTIONS.contains(&word.as_str()) {
                words.next();
                continue;
            }
            if word.starts_with('-') || word.starts_with('.') || word.starts_with('/') || word.contains("://") {
                continue;
            }
            found.extend(strip_version(&word));
        }
    }
    found
}

/// What `cargo add` names, versions removed.
pub fn cargo_packages(command: &str) -> Vec<String> {
    let mut found = Vec::new();
    for segment in segments(command) {
        let Some(verb) = CARGO_ADD.find(segment) else { continue };
        let words = tokenize(&segment[verb.end()..]);
        found.extend(words.iter().filter(|word| !word.starts_with('-')).filter_map(|word| strip_version(word)));
    }
    found
}

/// Words split at whitespace, a quoted span joining its word without the quotes.
fn tokenize(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if jstext::is_space(c) => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            None => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// `foo@1.2.3` is `foo`, `@scope/pkg@1` is `@scope/pkg`.
fn strip_version(word: &str) -> Option<String> {
    let name = if word.starts_with('@') {
        SCOPED.find(word).map_or("", |found| found.as_str())
    } else {
        word.split('@').next().unwrap_or("")
    };
    (!name.is_empty()).then(|| name.to_string())
}
