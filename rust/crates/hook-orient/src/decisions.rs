//! What the project is and what it last decided (lib/orient/decisions.mjs, `identity` of notices.mjs). Decisions come
//! from the database.

use std::collections::HashMap;

use hook_file_rules::doc_tree::{adopted_doc_tree, trunk_map};
use kit_base::jspath::{self, Style};
use kit_store::cache::Front;
use kit_store::frameworks::frameworks::framework_section;

use crate::decision_facts::{decisions, replacements};
use crate::records::first_existing;
use crate::{clip, Ctx};

const RECENT: usize = 6;
const LEGACY_LINES: usize = 5;
const TITLE_CLIP: usize = 120;
const REPLACEMENT_CLIP: usize = 100;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn identity(ctx: &mut Ctx) {
    let section = framework_section(&ctx.root, &join(&[&ctx.call.kit_root, "frameworks"]));
    if !section.is_empty() {
        ctx.out.push(section);
    }
    crate::promotion::section(ctx);
    if adopted_doc_tree(&ctx.root) {
        ctx.out.push("--- DOC TREE (navigate trunk → branch before searching; full index docs/TREE.md) ---".into());
        ctx.out.extend(trunk_map(&ctx.root).into_iter().map(|line| format!("  {line}")));
        ctx.out.push(String::new());
    }
}

/// The newest six, each superseded one with its replacement under it.
pub fn recent_lines(decisions: &[Front]) -> Vec<String> {
    let titles: HashMap<&str, &str> = decisions.iter().map(|d| (d.id.as_str(), d.title.as_str())).collect();
    let replaced = replacements(decisions);
    let from = decisions.len().saturating_sub(RECENT);
    let mut out: Vec<String> = decisions[from..]
        .iter()
        .map(|d| {
            let line = format!("  {} — {}", d.id, clip(&d.title, TITLE_CLIP));
            match replaced.get(d.id.as_str()) {
                Some(by) => {
                    let title = |id: &str| clip(titles.get(id).copied().unwrap_or(""), REPLACEMENT_CLIP);
                    let by: Vec<String> = by.iter().map(|id| format!("{id} — {}", title(id))).collect();
                    format!("{line}\n    SUPERSEDED BY {}", by.join("; "))
                }
                None => line,
            }
        })
        .collect();
    if from > 0 {
        out.push(format!("  +{from} more — q recent 30d"));
    }
    out
}

fn legacy(ctx: &mut Ctx) {
    let files = [join(&[&ctx.root, ".ai", "DECISIONS.md"]), join(&[&ctx.root, "DECISIONS.md"])];
    let Some(file) = first_existing(&files) else { return };
    let text = ctx.call.file_text(file);
    let lines: Vec<&str> = text.as_deref().unwrap_or("").split('\n').collect();
    let tail = lines[lines.len().saturating_sub(LEGACY_LINES)..].join("\n");
    ctx.block("--- DECISIONS (recent) ---", [tail]);
    if lines.len() > LEGACY_LINES {
        ctx.out.push(format!("  … ({} lines total) — full: tail -n 40 .ai/DECISIONS.md", lines.len()));
    }
}

pub fn recent(ctx: &mut Ctx) {
    match decisions(&ctx.call.env, &ctx.root).as_ref() {
        Ok(found) if !found.is_empty() => {
            let lines = recent_lines(found);
            ctx.block("--- Decisions (recent) ---", lines);
        }
        Ok(_) => legacy(ctx),
        Err(why) => ctx.block("--- Decisions (recent) ---", [format!("  {why}")]),
    }
}
