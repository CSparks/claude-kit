//! Rules still cited as authority after a later decision retired them (scripts/contract-rules/superseded-citations.mjs). The
//! `amends:` half is read by `q show` alone and stays JavaScript.

use std::fs;
use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;

use super::js;
use crate::dispatch::superseded_decisions::whole_superseded_ids;
use crate::js::pattern;
use crate::tickets::frontmatter::{field, frontmatter_block};

const VOID_STATUS: &[&str] = &["rejected", "withdrawn", "retired"];
const RECORDING_WINDOW: usize = 80;

#[derive(Clone, Debug, Default)]
pub struct DecisionEntry {
    pub id: String,
    pub supersedes: String,
    pub status: String,
}

/// Retired id and the ids that superseded it, in the order first met.
pub type Retired = Vec<(String, Vec<String>)>;

pub fn retired_from(entries: &[DecisionEntry]) -> Retired {
    let mut retired: Retired = Vec::new();
    for entry in entries.iter().filter(|e| !e.id.is_empty() && !VOID_STATUS.contains(&jstext::trim(&e.status))) {
        for id in whole_superseded_ids(&entry.supersedes) {
            match retired.iter_mut().find(|(seen, _)| *seen == id) {
                Some((_, by)) => by.push(entry.id.clone()),
                None => retired.push((id, vec![entry.id.clone()])),
            }
        }
    }
    retired
}

fn decision_entries(root: &str) -> io::Result<Vec<DecisionEntry>> {
    let dir = jspath::join(Style::native(), &[root, ".ai", "decisions"]);
    if !Path::new(&dir).exists() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir)? {
        names.extend(entry?.file_name().into_string().ok());
    }
    names.sort();
    let decision_file = pattern!(r"-D\d+[^\n\r\u{2028}\u{2029}]*\.md$");
    let mut out = Vec::new();
    for name in names.iter().filter(|n| decision_file.is_match(n)) {
        let bytes = fs::read(jspath::join(Style::native(), &[&dir, name]))?;
        let text = String::from_utf8_lossy(&bytes);
        let fm = frontmatter_block(&text);
        if !fm.is_empty() {
            out.push(DecisionEntry { id: field(fm, "id"), supersedes: field(fm, "supersedes"), status: field(fm, "status") });
        }
    }
    Ok(out)
}

/// From the `supersedes:` links of `<root>/.ai/decisions/`.
pub fn retired_decisions(root: &str) -> io::Result<Retired> {
    Ok(retired_from(&decision_entries(root)?))
}

#[derive(Clone, Debug, PartialEq)]
pub struct StaleCitation {
    pub id: String,
    pub by: Vec<String>,
    /// 1-based.
    pub line: usize,
}

/// The last `units` UTF-16 units of `text`.
fn tail(text: &str, units: usize) -> String {
    let skip = js::utf16_len(text).saturating_sub(units);
    String::from_utf16_lossy(&text.encode_utf16().skip(skip).collect::<Vec<u16>>())
}

/// One per citation of a retired decision. A citation inside a "supersedes <id>" clause records the replacement and is not
/// reported; `exempt` holds the ids whose citation stands.
pub fn stale_citations(text: &str, retired: &Retired, exempt: &[&str]) -> Vec<StaleCitation> {
    let cited = pattern!(r"[A-Z]+-D\d+");
    let recording = pattern!(r"(?i)supersede[sd]\b");
    let mut found = Vec::new();
    for m in cited.find_iter(text) {
        let id = m.as_str();
        let Some((_, by)) = retired.iter().find(|(seen, _)| seen == id) else { continue };
        if exempt.contains(&id) || recording.is_match(&tail(&text[..m.start()], RECORDING_WINDOW)) {
            continue;
        }
        found.push(StaleCitation { id: id.to_string(), by: by.clone(), line: text[..m.start()].matches('\n').count() + 1 });
    }
    found
}
