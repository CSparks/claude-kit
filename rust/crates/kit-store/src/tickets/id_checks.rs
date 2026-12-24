//! The integrity checks of `scripts/id-utils.mjs`: one id on two files, an id that disagrees with its file name and
//! regression tickets without their links.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use super::frontmatter::{field, frontmatter_block, list_field};
use super::id_utils::{id_from_filename, item_file, names, read_text, scan_stores, subdirs, Item};
use super::lapse_rule::LAPSE_LABEL;

const PROVENANCE_OK: &[&str] = &["inferred", "given"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collision {
    pub id: String,
    pub files: Vec<String>,
}

pub fn find_collisions(items: &[Item]) -> Vec<Collision> {
    let mut by_id: Vec<Collision> = Vec::new();
    let mut seen = HashMap::new();
    for item in items.iter().filter(|item| !item.id.is_empty()) {
        let at = *seen.entry(item.id.as_str()).or_insert_with(|| {
            by_id.push(Collision { id: item.id.clone(), files: Vec::new() });
            by_id.len() - 1
        });
        by_id[at].files.push(item.rel_path());
    }
    by_id.retain(|c| c.files.len() > 1);
    by_id
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub file: String,
    pub fm_id: String,
    pub file_id: String,
}

pub fn find_mismatches(items: &[Item]) -> Vec<Mismatch> {
    items
        .iter()
        .filter(|i| !i.fm_id.is_empty() && !i.file_id.is_empty() && i.fm_id != i.file_id)
        .map(|i| Mismatch { file: i.rel_path(), fm_id: i.fm_id.clone(), file_id: i.file_id.clone() })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub id: String,
    pub file: String,
    pub rel: &'static str,
    pub reason: &'static str,
}

/// Regression tickets without provenance links, and done ones without a fixing commit unless lapsed.
pub fn find_regression_gaps(ai_dir: &Path) -> Vec<Gap> {
    let mut gaps = Vec::new();
    for sub in subdirs("tickets") {
        let dir = ai_dir.join(&sub);
        for (file, _) in names(&dir).unwrap_or_default() {
            if !item_file(&file) {
                continue;
            }
            let Ok(text) = read_text(&dir.join(&file)) else { continue };
            let fm = frontmatter_block(&text);
            if fm.is_empty() || field(fm, "type") != "regression" {
                continue;
            }
            let own = field(fm, "id");
            let id = if own.is_empty() { id_from_filename(&file).to_string() } else { own };
            let linked = !field(fm, "regressed_from").is_empty()
                || !field(fm, "causing_commit").is_empty()
                || PROVENANCE_OK.contains(&field(fm, "provenance").as_str());
            let path = format!("{sub}/{file}");
            if !linked {
                let reason = "missing provenance links (regressed_from / causing_commit / provenance:)";
                gaps.push(Gap { id: id.clone(), file: path.clone(), rel: "regressed_from|causing_commit", reason });
            }
            let lapsed = list_field(fm, "labels").iter().any(|label| label == LAPSE_LABEL);
            if field(fm, "status") == "done" && field(fm, "fixed_commit").is_empty() && !lapsed {
                gaps.push(Gap { id, file: path, rel: "fixed_commit", reason: "done regression missing fixed_commit" });
            }
        }
    }
    gaps
}

/// One `t link <id> <rel> <ref>` per distinct missing link.
pub fn regression_remedy(gaps: &[Gap]) -> String {
    let mut rels: Vec<&str> = Vec::new();
    for gap in gaps {
        if !rels.contains(&gap.rel) {
            rels.push(gap.rel);
        }
    }
    let lines: Vec<String> = rels
        .into_iter()
        .map(|rel| format!("t link <id> {rel} <{}>", if rel == "fixed_commit" { "fixing sha" } else { "ref" }))
        .collect();
    lines.join("  and  ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdCheck {
    pub duplicates: Vec<Collision>,
    pub mismatches: Vec<Mismatch>,
    pub regression_gaps: Vec<Gap>,
}

pub fn check_ids(ai_dir: &Path) -> io::Result<IdCheck> {
    let items = scan_stores(ai_dir)?;
    Ok(IdCheck {
        duplicates: find_collisions(&items),
        mismatches: find_mismatches(&items),
        regression_gaps: find_regression_gaps(ai_dir),
    })
}
