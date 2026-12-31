//! What a project's framework offers for each kind of work, as a session or an agent is shown it. The framework keeps the
//! map itself, `START.md` beside its crate index: a table of work, system, guide and the words people use for the work.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_store::frameworks::framework_first::crate_index_file;
use kit_store::frameworks::frameworks::{frameworks_for, Framework};
use kit_store::frameworks::lessons::lessons_file;
use kit_store::tickets::gate_tokens::FRAMEWORK_CHECKED;
use regex::Regex;

const MAP: &str = "START.md";
/// Where a framework without a crate index keeps it, under its checkout.
const DOCS: &str = "docs";
/// The most bytes of rows shown at a start; the rest are counted and left to the file.
pub const ROWS_BYTES: usize = 3000;
/// The most rows shown for one message, those it says most words of first.
pub const ROWS_A_MESSAGE: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub work: String,
    pub system: String,
    pub guide: String,
    /// Lower case, one space between the parts of a phrase.
    words: Vec<String>,
}

impl Row {
    pub fn line(&self) -> String {
        format!("  - {}: {}. Read {}.", self.work, self.system, self.guide)
    }
}

/// The words of `text` in lower case with one space around each. A name with hyphens (`road-generator`) is one word.
fn spaced(text: &str) -> String {
    let lower = text.to_lowercase();
    let parts = lower.split(|c: char| !c.is_alphanumeric() && c != '-').map(|word| word.trim_matches('-'));
    let words: Vec<&str> = parts.filter(|word| !word.is_empty()).collect();
    format!(" {} ", words.join(" "))
}

/// A table row of four cells whose words are given; the head and the ruled line have none.
fn row_of(line: &str) -> Option<Row> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    let cells: Vec<String> = inner.split('|').map(|cell| cell.trim().replace('`', "")).collect();
    let [work, system, guide, words] = cells.try_into().ok()?;
    if work.starts_with("--") || words == "Words" {
        return None;
    }
    let words = words.split(',').map(|word| spaced(word).trim().to_string()).filter(|word| !word.is_empty()).collect();
    Some(Row { work, system, guide, words })
}

pub fn rows_of(text: &str) -> Vec<Row> {
    text.lines().filter_map(row_of).collect()
}

fn joined(root: &str, relative: &str) -> String {
    jspath::join(Style::native(), &[root, relative])
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The map's path from the project's root, None for a framework that says nowhere where its documents are.
fn map_path(framework: &Framework) -> Option<String> {
    let given = |path: &Option<String>| path.clone().filter(|path| !path.is_empty());
    let folder = given(&framework.crates)
        .map(|index| parent(&index).to_string())
        .or_else(|| given(&framework.submodule).map(|checkout| format!("{checkout}/{DOCS}")))?;
    Some(format!("{folder}/{MAP}"))
}

fn rows(root: &str, framework: &Framework) -> Vec<Row> {
    let text = map_path(framework).and_then(|path| local_files::read(&joined(root, &path)).ok());
    text.map_or(Vec::new(), |bytes| rows_of(&String::from_utf8_lossy(&bytes)))
}

fn adopted(root: &str, kit_root: &str) -> Vec<Framework> {
    frameworks_for(root, &joined(kit_root, "frameworks"))
}

fn name(framework: &Framework) -> &str {
    framework.name.as_deref().unwrap_or("a framework")
}

fn map_lines(root: &str, framework: &Framework) -> Vec<String> {
    let Some(path) = map_path(framework) else {
        return vec![format!("  {} names no folder of documents, so there is no map of it.", name(framework))];
    };
    let rows = rows(root, framework);
    if rows.is_empty() {
        return vec![format!("  It has no map from the kind of work to its systems yet ({path} is missing or has no table).")];
    }
    let checkout = parent(parent(&path));
    let mut out = vec![format!("  By kind of work, the system to use and what to read before writing code (paths in {checkout}/; the map is {path}):")];
    let mut bytes = 0;
    let shown = rows.iter().map(Row::line).take_while(|line| {
        bytes += line.len() + 1;
        bytes <= ROWS_BYTES
    });
    out.extend(shown);
    let left = rows.len() + 1 - out.len();
    if left > 0 {
        out.push(format!("  … {left} more in {path}"));
    }
    out
}

/// The bold openings of the contract's paragraphs and list items: its rules without their reasons.
fn contract_rules(body: &str) -> String {
    static OPENING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?ms)^[ \t]*(?:[-*][ \t]+)?\*\*(.+?)\*\*").expect("fixed pattern"));
    let rules = OPENING.captures_iter(body).map(|found| found[1].split_whitespace().collect::<Vec<_>>().join(" "));
    rules.map(|rule| rule.trim_end_matches(['.', ':']).to_string()).collect::<Vec<_>>().join("; ")
}

fn framework_lines(root: &str, kit_root: &str, framework: &Framework) -> Vec<String> {
    let name = name(framework);
    let mut out = vec![
        format!("--- THIS PROJECT USES {name} ---"),
        format!("  Common problems always go through {name} and improve it; only unique code stays in this project."),
    ];
    out.extend(map_lines(root, framework));
    if crate_index_file(root, framework).is_some() {
        let index = framework.crates.as_deref().unwrap_or("");
        let form = FRAMEWORK_CHECKED.form;
        out.push(format!("  Anything else: {index} (crate index) and each candidate's surface, before proposing a mechanism. A plan, a plan dispatch or a design brief cites them: {form}."));
    }
    if lessons_file(root, framework).is_some() {
        let ledger = framework.lessons.as_deref().unwrap_or("");
        out.push(format!("  Solved problems: {ledger}, before rendering, perf, asset, streaming or crate-structure work; cite them: [lessons-checked: L-R01, …]."));
    }
    let rules = contract_rules(&framework.body);
    let contract = joined(kit_root, &format!("frameworks/{name}.md"));
    out.push(match rules.is_empty() {
        true => format!("  Its contract binds here: {contract}"),
        false => format!("  Its contract binds here: {rules}. In full: {contract}"),
    });
    out
}

/// What a session or an agent is told of the project's frameworks at its start, empty without one.
pub fn start_lines(root: &str, kit_root: &str) -> Vec<String> {
    adopted(root, kit_root).iter().flat_map(|framework| framework_lines(root, kit_root, framework)).collect()
}

/// A row and the framework it is of.
pub struct Found {
    pub framework: String,
    pub row: Row,
}

/// `text` without what names files and settings: tags, paths and quoted code.
fn prose(text: &str) -> String {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[0-9A-Za-z_-]+:[^\]]*\]|`[^`\n]*`|\S*[/\\]\S*").expect("fixed pattern"));
    NAMES.replace_all(text, " ").into_owned()
}

/// Every row `text` says a word of, the one with the most words first.
pub fn rows_about(root: &str, kit_root: &str, text: &str) -> Vec<Found> {
    let said = spaced(&prose(text));
    let mut found: Vec<(usize, Found)> = Vec::new();
    for framework in adopted(root, kit_root) {
        for row in rows(root, &framework) {
            let hits = row.words.iter().map(|word| said.matches(&format!(" {word} ")).count()).sum();
            if hits > 0 {
                found.push((hits, Found { framework: name(&framework).to_string(), row }));
            }
        }
    }
    found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
    found.into_iter().map(|(_, row)| row).collect()
}
