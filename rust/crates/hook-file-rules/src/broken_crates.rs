//! The per-crate "does not compile" marker of a shared checkout (hooks/lib/broken-crates.mjs). A finished cargo check
//! that failed in a crate's file marks that crate; a later check that passes over it clears it. The marker names the
//! first error, who edited the crate since it last compiled and since when it has not. Machine-local state beside the
//! build slots; every path fails open.

mod attribute;
mod foreign;
mod gone;
mod messages;

use std::fs;
use std::path::Path;

use kit_base::jspath::{join, resolve, Style};
use kit_base::{jstext, local_files, Env};
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_store::checkout_holder::Holders;
use kit_store::tickets::js_text::date_parse;
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use crate::pattern::{lazy, lazy_around, slashed};

pub use attribute::{mark_broken, Failure};
pub use foreign::judged;
pub use messages::{anothers_text, blocked_text, broken_lines, culprit_text, left_broken_note, LeftBroken};

const DIR_NAME: &str = "broken-crates";
const EXPIRES_MS: i64 = 2 * 60 * 60 * 1000;
const NAME_HEX: usize = 16;
const SITE_LINES: usize = 3;
const ERRORS_MAX: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marker {
    pub crate_dir: String,
    pub tree: String,
    pub error: String,
    pub writer: String,
    pub label: String,
    pub since: String,
    pub checked_at: String,
    pub checker: Option<String>,
    pub told: Vec<String>,
    /// The crate's first failing file and the SHA-1 of its bytes at the failure, empty when the output named none. The
    /// build queue lets an edit of exactly that file go first (scripts/broker/fix-turn.mjs).
    pub file: String,
    pub hash: String,
    /// The failure's further errors, after `error`.
    pub others: Vec<String>,
    /// The targets cargo said did not compile, as it names them: `lib`, `lib test`, `test "name"`.
    pub targets: Vec<String>,
    /// The writers it cannot be told between, with `writer` empty.
    pub candidates: Vec<String>,
    /// Those of the candidates who edited the failing file, when any did.
    pub editors: Vec<String>,
}

/// SHA-1 of a file's bytes, empty when there is none to read.
fn file_hash(file: &str) -> String {
    fs::read(file).map_or_else(|_| String::new(), |bytes| Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect())
}

impl Marker {
    fn from_value(value: &Value) -> Option<Marker> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let list = |key: &str| {
            let items = value.get(key).and_then(Value::as_array);
            items.map_or_else(Vec::new, |list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        };
        value.is_object().then(|| Marker {
            crate_dir: text("crate"),
            tree: text("tree"),
            error: text("error"),
            writer: text("writer"),
            label: text("label"),
            since: text("since"),
            checked_at: text("checkedAt"),
            checker: value.get("checker").and_then(Value::as_str).map(str::to_string),
            told: list("told"),
            file: text("file"),
            hash: text("hash"),
            others: list("others"),
            targets: list("targets"),
            candidates: list("candidates"),
            editors: list("editors"),
        })
    }

    fn to_value(&self) -> Value {
        let mut map = Map::new();
        for (key, text) in [
            ("crate", &self.crate_dir),
            ("tree", &self.tree),
            ("error", &self.error),
            ("writer", &self.writer),
            ("label", &self.label),
            ("since", &self.since),
            ("checkedAt", &self.checked_at),
        ] {
            map.insert(key.into(), text.clone().into());
        }
        if let Some(checker) = &self.checker {
            map.insert("checker".into(), checker.clone().into());
        }
        map.insert("told".into(), self.told.clone().into());
        map.insert("file".into(), self.file.clone().into());
        map.insert("hash".into(), self.hash.clone().into());
        let lists = [("others", &self.others), ("targets", &self.targets), ("candidates", &self.candidates), ("editors", &self.editors)];
        for (key, list) in lists.into_iter().filter(|(_, list)| !list.is_empty()) {
            map.insert(key.into(), list.clone().into());
        }
        Value::Object(map)
    }

    /// Whether the error lies in a file that others among the candidates edited and `writer` did not.
    pub fn is_anothers(&self, writer: &str) -> bool {
        !self.editors.is_empty() && !self.editors.iter().any(|e| e == writer)
    }

    /// Whether `writer` broke the crate or may have.
    pub fn names(&self, writer: &str) -> bool {
        !writer.is_empty() && (self.writer == writer || self.candidates.iter().any(|c| c == writer))
    }

    fn lib_in(&self, scope: &[String]) -> bool {
        let lib = join(Style::native(), &[&self.crate_dir, "src", "lib.rs"]);
        in_scope(&lib, &scope.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

/// The marker folder.
#[derive(Clone, Debug)]
pub struct Markers {
    pub dir: String,
}

/// The stores a marker's writer is read from.
pub struct Writers<'a> {
    pub turns: &'a TurnStore,
    pub holders: &'a Holders,
    pub env: &'a Env,
}

impl Markers {
    pub fn of(env: &Env) -> Markers {
        Markers { dir: join(Style::native(), &[&slot_dir(env), DIR_NAME]) }
    }

    fn file_of(&self, crate_dir: &str) -> String {
        let digest = Sha1::digest(slashed(crate_dir).to_lowercase().as_bytes());
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        join(Style::native(), &[&self.dir, &format!("{}.json", &hex[..NAME_HEX])])
    }

    fn read_marker(path: &str) -> Option<Marker> {
        let value: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        Marker::from_value(&value)
    }

    fn write_marker(&self, marker: &Marker) {
        // A marker is a courtesy: a failed write breaks nothing.
        let _ = fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(self.file_of(&marker.crate_dir), format!("{}\n", jstext::to_json(&marker.to_value()))));
    }

    fn remove(&self, crate_dir: &str) {
        let _ = fs::remove_file(self.file_of(crate_dir));
    }

    /// The live markers, oldest first. A marker no check refreshed in two hours, or whose crate or failing target is gone, is
    /// removed.
    pub fn read(&self, now_ms: i64) -> Vec<Marker> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let mut live = Vec::new();
        for name in names.iter().filter(|n| n.ends_with(".json")) {
            let path = join(Style::native(), &[&self.dir, name]);
            let marker = Self::read_marker(&path).filter(|m| {
                date_parse(&m.checked_at).is_some_and(|at| now_ms - at < EXPIRES_MS) && Path::new(&m.crate_dir).exists() && !gone::went_with_its_file(m)
            });
            match marker {
                Some(marker) => live.push(marker),
                None => {
                    let _ = fs::remove_file(path);
                }
            }
        }
        live.sort_by(|a, b| a.since.cmp(&b.since));
        live
    }

    /// Removes the markers a passing check over `scope` covers; with `checked_before`, only those whose last failing
    /// check was no later.
    pub fn clear_covered(&self, scope: &[String], checked_before: Option<i64>, now_ms: i64) -> Vec<Marker> {
        self.clear_proven(scope, checked_before, now_ms, &|_| true)
    }

    /// The same for those of them `proven` says compiled.
    pub fn clear_proven(&self, scope: &[String], checked_before: Option<i64>, now_ms: i64, proven: &dyn Fn(&Marker) -> bool) -> Vec<Marker> {
        if scope.is_empty() {
            return Vec::new();
        }
        let in_time = |m: &Marker| {
            let at = if m.checked_at.is_empty() { &m.since } else { &m.checked_at };
            checked_before.is_none_or(|limit| date_parse(at).unwrap_or(0) <= limit)
        };
        let covered: Vec<Marker> = self.read(now_ms).into_iter().filter(|m| m.lib_in(scope) && in_time(m) && proven(m)).collect();
        covered.iter().for_each(|m| self.remove(&m.crate_dir));
        covered
    }

    /// Removes the covered markers whose failing file is no longer the one that failed: what a check that proved nothing
    /// may still clear.
    pub fn clear_changed(&self, scope: &[String], now_ms: i64) {
        let changed = |m: &Marker| m.hash.is_empty() || file_hash(&m.file) != m.hash;
        self.broken_in(scope, now_ms).iter().filter(|m| changed(m)).for_each(|m| self.remove(&m.crate_dir));
    }

    /// The live markers whose crate a check over `scope` compiles.
    pub fn broken_in(&self, scope: &[String], now_ms: i64) -> Vec<Marker> {
        self.read(now_ms).into_iter().filter(|m| m.lib_in(scope)).collect()
    }

    /// The markers naming `writer`, alone or among several, that it was not yet told of.
    pub fn broken_for(&self, writer: &str, now_ms: i64) -> Vec<Marker> {
        self.read(now_ms).into_iter().filter(|m| m.names(writer) && !m.told.iter().any(|t| t == writer)).collect()
    }

    pub fn mark_told(&self, marker: &Marker, writer: &str) {
        if let Some(mut current) = Self::read_marker(&self.file_of(&marker.crate_dir)) {
            if !current.told.iter().any(|t| t == writer) {
                current.told.push(writer.to_string());
            }
            self.write_marker(&current);
        }
    }
}

/// The error lines of cargo's output, each with the site under it, as many as a notice carries.
pub fn errors(output: &str) -> Vec<String> {
    let lines: Vec<&str> = lazy!(r"\r?\n").split(output).collect();
    let error = lazy_around!(r"^{S}*(?:{NS}+?:[0-9]+:[0-9]+:{S}+)?error(?:\[E[0-9]+\])?:{S}*(?!aborting|could not compile)([^\r\x{2028}\x{2029}]+)$");
    let arrow = lazy!(r"^{S}*-->{S}+({NS}+?:[0-9]+:[0-9]+)");
    let at = lines.iter().enumerate().filter(|(_, line)| error.is_match(line).unwrap_or(false));
    at.take(ERRORS_MAX)
        .map(|(at, line)| {
            let site = lines[at + 1..].iter().take(SITE_LINES).find_map(|l| arrow.captures(l));
            let site = site.map_or_else(String::new, |found| format!(" ({})", &found[1]));
            format!("{}{site}", jstext::trim(line))
        })
        .collect()
}

/// The first error line of cargo's output with the site under it, empty when none.
pub fn first_error(output: &str) -> String {
    errors(output).into_iter().next().unwrap_or_default()
}

/// The crate folders of the packages a check's `could not compile ... due to N previous errors` lines name, found among
/// the manifests of its `scope`. A bare `could not compile` (a compiler that died) names none, and neither does one under a
/// failed link: the sources compile.
pub fn package_crates(output: &str, scope: &[String], cwd: &str) -> Vec<String> {
    let failed = lazy!(r"could not compile `([^`]+)`[^\n]*(?-u:\b)due to (?:[0-9]+ )?previous errors?");
    let header = lazy!(r"^{S}*(?:{NS}+?:[0-9]+:[0-9]+:{S}+)?error(?:\[E[0-9]+\])?:");
    let mut names: Vec<String> = Vec::new();
    let mut is_link = false;
    for line in output.lines() {
        if let Some(found) = failed.captures(line) {
            if !is_link {
                names.push(found[1].to_string());
            }
            is_link = false;
        } else if header.is_match(line) && !line.contains("error: aborting due to") {
            is_link = line.contains("error: linking with `");
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    let style = Style::native();
    let mut found: Vec<String> = Vec::new();
    for entry in scope.iter().filter(|s| !s.starts_with('!')) {
        let manifest = if entry.to_lowercase().ends_with("cargo.toml") { entry.clone() } else { join(style, &[entry, "Cargo.toml"]) };
        let Ok(bytes) = local_files::read(&resolve(style, cwd, &[&manifest])) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let name = lazy!(r#"(?m)^{S}*name{S}*={S}*"([^"]+)""#).captures(&text);
        if name.is_some_and(|n| names.iter().any(|x| *x == n[1])) {
            let dir = resolve(style, cwd, &[&manifest, ".."]);
            if !found.contains(&dir) {
                found.push(dir);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
