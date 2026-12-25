//! The open bugs a landing touches (hooks/lib/open-bugs-reaching.mjs). The database names the open, urgent bug
//! tickets; each of those is read for its `files:` list and text. Git says what the landed commits changed, so
//! this starts git, on the rare stop that landed work.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use hook_core::Call;
use hook_reply_rules::landed_commits::CODE;
use kit_base::jspath::{self, Style};
use kit_store::cache::{is_indexed, project_items, Query, Unavailable};
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

use crate::evidence::{changes_member, cites, lines_of, own_paths, version_bump_only, Hubs};
use crate::handoff::without_handoff_lists;

const SETTLED: [&str; 5] = ["review", "done", "superseded", "wontfix", "rejected"];
const URGENT: [&str; 2] = ["high", "critical"];
const GENERIC_NAME: &str = "CMakeLists.txt";
const ENTRY_STEMS: [&str; 3] = ["main", "entry", "lib"];

#[derive(Debug, Default)]
pub struct OpenBug {
    pub id: String,
    pub title: String,
    pub priority: String,
    pub matched: Vec<String>,
}

fn urgent(priority: &str, title: &str) -> bool {
    URGENT.contains(&priority.to_lowercase().as_str()) || title.to_lowercase().contains("crash")
}

/// The ticket files that can be an open, urgent bug, by what the database holds of them.
fn candidates(call: &Call, root: &str) -> Result<Vec<String>, Unavailable> {
    let items = match project_items(&call.env, root, Query { stores: &["tickets"], ..Query::default() }) {
        Ok(items) => items,
        // A database that answers and holds no file of the project says it has no items.
        Err(why) => {
            let scope = read_id_config(Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key;
            return if is_indexed(&call.env, &scope) == Ok(false) { Ok(Vec::new()) } else { Err(why) };
        }
    };
    Ok(items
        .into_iter()
        .filter(|(item, _)| {
            let direct = item.file.split_once('/').map(|(_, name)| name).filter(|name| !name.contains('/'));
            direct.is_some_and(|name| name.ends_with(".md") && !name.starts_with('_') && name != "INDEX.md")
                && item.kind == "bug"
                && !SETTLED.contains(&item.status.as_str())
                && urgent(&item.priority, &item.title)
        })
        .map(|(_, path)| path)
        .collect())
}

fn pattern(text: &str) -> Option<Regex> {
    Regex::new(text).ok()
}

/// The value of a `key: value` line.
fn line(text: &str, key: &str) -> String {
    pattern(&format!(r"(?mR)^{key}:[ \t]*(.*)$")).and_then(|re| re.captures(text).map(|m| m[1].trim().to_string())).unwrap_or_default()
}

/// The paths the ticket's `files:` frontmatter lists, inline (`[a, b]`) or as `- a` lines below the key.
fn listed_files(text: &str) -> Vec<String> {
    let (Some(front), Some(block)) = (pattern(r"^---\r?\n([\s\S]*?)\r?\n---"), pattern(r"(?m)^files:[ \t]*([^\r\n]*)\r?\n((?:[ \t]*-[ \t]+[^\n]*\n?)*)")) else { return Vec::new() };
    let front = format!("{}\n", front.captures(text).map(|m| m.get(1).map_or("", |g| g.as_str())).unwrap_or(""));
    let Some(found) = block.captures(&front) else { return Vec::new() };
    let inline = found[1].trim_start_matches('[').trim_end_matches(']').to_string();
    let below = found[2].split('\n').map(|l| l.trim_start_matches([' ', '\t']).strip_prefix('-').map_or(l, |rest| rest.trim_start()));
    inline
        .split(',')
        .chain(below)
        .map(|f| f.trim().trim_matches(['"', '\'']).to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// A named path reaches a changed file when it is that file's full path, or a suffix of it holding a folder that no
/// other file of the repo shares; a bare file name never matches.
fn reaches(named: &str, path: &str, known: &BTreeSet<String>) -> bool {
    let tail = format!("/{named}");
    path == named || (named.contains('/') && path.ends_with(&tail) && known.iter().filter(|k| *k == named || k.ends_with(&tail)).count() == 1)
}

/// What a landing changed, read once for every candidate.
struct Landing<'a> {
    call: &'a Call,
    root: &'a str,
    shas: &'a [&'a str],
    changed: Vec<String>,
    known: BTreeSet<String>,
    hubs: Hubs,
}

impl<'a> Landing<'a> {
    fn new(call: &'a Call, root: &'a str, shas: &'a [&'a str]) -> Landing<'a> {
        let mut changed: Vec<String> = Vec::new();
        for sha in shas {
            for path in lines_of(call, root, &["diff-tree", "--no-commit-id", "--name-only", "-r", "--root", sha]) {
                if !changed.contains(&path) {
                    changed.push(path);
                }
            }
        }
        let mut known: BTreeSet<String> = lines_of(call, root, &["ls-files"]).into_iter().collect();
        known.extend(changed.iter().cloned());
        Landing { call, root, shas, changed, known, hubs: Hubs::default() }
    }

    /// The changed files the ticket's text or `files:` list names.
    fn named_by(&mut self, text: &str, id: &str) -> Vec<String> {
        let extensions = CODE.join("|");
        let (Some(paths), Some(symbols)) = (
            pattern(&format!(r"(?:[0-9A-Za-z_.-]+/)*[0-9A-Za-z_.-]+\.(?:{extensions})(?-u:\b)")),
            pattern(r"(?-u:\b)([A-Z][A-Za-z0-9_]{3,})::([0-9A-Za-z_]+)"),
        ) else {
            return Vec::new();
        };
        let named: BTreeSet<&str> = paths
            .find_iter(text)
            .map(|found| {
                let mut name = found.as_str();
                while let Some(rest) = name.strip_prefix("./") {
                    name = rest;
                }
                name
            })
            .filter(|name| base_name(name) != GENERIC_NAME)
            .collect();
        let listed = listed_files(text);
        let mut members: HashMap<&str, BTreeSet<&str>> = HashMap::new();
        for found in symbols.captures_iter(text) {
            if let (Some(name), Some(member)) = (found.get(1), found.get(2)) {
                members.entry(name.as_str()).or_default().insert(member.as_str());
            }
        }
        let mut own: Option<BTreeSet<String>> = None;
        let mut matched = Vec::new();
        for path in &self.changed {
            let by_listed = listed.iter().any(|f| reaches(f, path, &self.known));
            // An entry file is shared wiring: a mention in passing never reaches it, only the `files:` list does.
            let entry = ENTRY_STEMS.iter().any(|s| stem(base_name(path)).eq_ignore_ascii_case(s));
            let by_text = !by_listed
                && !entry
                && named.iter().any(|f| reaches(f, path, &self.known))
                && !self.hubs.is_hub(self.call, self.root, path)
                && {
                    let own = own.get_or_insert_with(|| own_paths(self.call, self.root, id));
                    own.is_empty() || own.contains(path)
                };
            let by_member = || members.get(stem(base_name(path))).is_some_and(|m| changes_member(self.call, self.root, self.shas, path, m));
            if by_listed || by_text || by_member() {
                matched.push(path.clone());
            }
        }
        matched
    }
}

/// The open bugs the landed commits reach, and why they could not be looked up.
pub fn open_bugs(call: &Call, root: &str, shas: &[&str]) -> Result<Vec<OpenBug>, Unavailable> {
    let files = candidates(call, root)?;
    if files.is_empty() || shas.is_empty() {
        return Ok(Vec::new());
    }
    let mut landing = Landing::new(call, root, shas);
    let messages: Vec<String> = shas.iter().flat_map(|sha| lines_of(call, root, &["log", "-1", "--format=%B", sha])).collect();
    let messages = messages.join("\n");
    let mut bumps: HashMap<String, bool> = HashMap::new();
    let mut found = Vec::new();
    for file in files {
        if call.time_is_up() {
            break;
        }
        let Some(text) = call.file_text(&file) else { continue };
        let id = line(&text, "id");
        if !id.is_empty() && cites(&messages, &id) {
            continue;
        }
        let mut matched = landing.named_by(&without_handoff_lists(&text), &id);
        matched.retain(|path| !*bumps.entry(path.clone()).or_insert_with(|| version_bump_only(call, root, shas, path)));
        if !matched.is_empty() {
            found.push(OpenBug { id, title: line(&text, "title"), priority: line(&text, "priority"), matched });
        }
    }
    Ok(found)
}
