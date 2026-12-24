//! A framework's lessons ledger (hooks/lib/lessons.mjs): the solved problems every consumer must not hit again.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;

use super::frameworks::Framework;
use crate::js::pattern;

const HEADING_CAP: usize = 60;

/// The ledger's absolute path, or None when the framework names none or it is absent.
pub fn lessons_file(root: &str, framework: &Framework) -> Option<String> {
    let relative = framework.lessons.as_deref().filter(|p| !p.is_empty())?;
    let file = jspath::join(Style::native(), &[root, relative]);
    Path::new(&file).exists().then_some(file)
}

fn lines(file: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    String::from_utf8_lossy(&bytes).split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect()
}

/// The ids (`L-R01`) the ledger defines, in the order first seen.
pub fn lesson_ids(file: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in lines(file) {
        if let Some(found) = pattern!(r"^###\s+(L-[A-Z]\d+)\b").captures(&line) {
            let id = found[1].to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Section and lesson headings, status tags stripped.
pub fn lesson_headings(file: &str) -> Vec<String> {
    lines(file)
        .iter()
        .filter(|l| pattern!(r"^(##|###)\s+").is_match(l))
        .map(|l| jstext::trim(&pattern!(r"\s*\[[^\]]*\]\s*$").replace(&pattern!(r"^#+\s+").replace(l, ""), "")).to_string())
        .take(HEADING_CAP)
        .collect()
}

/// The orientation block lines, empty when the repo has no ledger.
pub fn lessons_section(root: &str, framework: &Framework) -> Vec<String> {
    let Some(file) = lessons_file(root, framework) else { return Vec::new() };
    let name = framework.name.as_deref().unwrap_or("null");
    let ledger = framework.lessons.as_deref().unwrap_or("");
    let mut out = vec![format!(
        "--- FRAMEWORK LESSONS: {name} ({ledger}; solved problems, read before rendering, perf, asset, streaming or crate-structure work; cite them as [lessons-checked: L-R01, …]) ---"
    )];
    out.extend(lesson_headings(&file).iter().map(|h| format!("  {h}")));
    out.push(String::new());
    out
}

/// Every ledger path found for the frameworks a repo uses.
pub fn ledger_files(root: &str, frameworks: &[Framework]) -> Vec<String> {
    frameworks.iter().filter_map(|f| lessons_file(root, f)).collect()
}
