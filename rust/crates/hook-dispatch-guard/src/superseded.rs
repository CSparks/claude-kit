//! `dispatch-superseded` (hooks/dispatch-superseded.mjs): a brief that cites a decision a later one supersedes is told
//! the replacement. A warning. The decisions come from the work-item database.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::cache::{project_documents, Unavailable};
use kit_store::dispatch::superseded_decisions::whole_superseded_ids;

use crate::facts::Facts;
use crate::text::{pattern, tail16};

pub(crate) const SUPERSEDED_CHECK: &str = "dispatch-superseded";
const VOID_STATUS: [&str; 3] = ["rejected", "withdrawn", "retired"];
const RECORDING_WINDOW: usize = 80;

/// The decision ids the brief leans on, each once; one inside a "supersedes <id>" clause records the replacement.
fn cited(prompt: &str) -> Vec<&str> {
    let mut ids: Vec<&str> = Vec::new();
    for found in pattern!(r"[A-Z]+-D[0-9]+").find_iter(prompt) {
        let before = tail16(&prompt[..found.start()], RECORDING_WINDOW);
        if !ids.contains(&found.as_str()) && !pattern!(r"(?i)supersede[sd](?-u:\b)").is_match(before) {
            ids.push(found.as_str());
        }
    }
    ids
}

/// One line per cited decision that a decision of this repo's store retires.
pub(crate) fn superseded_warnings(facts: &Facts) -> Result<Vec<String>, Unavailable> {
    let ids = cited(facts.prompt);
    if ids.is_empty() || !Path::new(&jspath::join(Style::native(), &[facts.root, ".ai", "decisions"])).exists() {
        return Ok(Vec::new());
    }
    let decisions = project_documents(&facts.call.env, facts.root, &["decisions"], &[])?;
    let retiring: Vec<(&str, Vec<String>)> = decisions
        .iter()
        .filter(|d| d.file.matches('/').count() == 1 && !d.id.is_empty() && !VOID_STATUS.contains(&jstext::trim(&d.status)))
        .map(|d| (d.id.as_str(), whole_superseded_ids(&d.supersedes)))
        .collect();
    let lines = ids.into_iter().filter_map(|id| {
        let by: Vec<&str> = retiring.iter().flat_map(|(by, old)| old.iter().filter(|o| *o == id).map(move |_| *by)).collect();
        let first = by.first()?;
        let all = by.join(", ");
        Some(format!("NOTE: this brief cites {id}, which is superseded by {all} (KIT-T1374): cite {all}; {id} no longer stands as written (q show {first}). Check id: {SUPERSEDED_CHECK}."))
    });
    Ok(lines.collect())
}
