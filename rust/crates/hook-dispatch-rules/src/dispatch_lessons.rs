//! The `lessons-checked` check of the dispatch gate (hooks/dispatch-lessons.mjs).

use kit_base::jstext;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::frameworks::lessons::{ledger_files, lesson_ids};
use kit_store::tickets::gate_tokens::LESSONS_CHECKED;

use crate::context::Dispatch;
use crate::js::re;

pub const LESSONS_CHECK: &str = "lessons-checked";

/// Does the brief touch rendering, performance, assets or streaming. A crate-internal module path names code.
pub fn lessons_work(prompt: &str) -> bool {
    let text = re!(r"\S*[\\/]src[\\/]\S*").replace_all(prompt, " ");
    re!(r"(?i)\b(?:render(?:ing|er)?|shaders?|wgsl|meshes|mesh|instanc(?:e|es|ing)|draw calls?|shadows?|lighting|lods?|textures?|materials?|bakes?|baking|assets?|glb|scatter|chunks?|streaming|frame time|fps|profil(?:e|ing)|performance|perf|cpu cost|gpu|culling)\b").is_match(&text)
}

pub(crate) fn is_patch_worker(kind: &str) -> bool {
    re!(r"(?i)(?:^|:)patch-worker$").is_match(kind)
}

pub fn lessons_block(call: &Dispatch, footer: &str) -> Option<String> {
    let kind = call.agent_type();
    if !is_patch_worker(kind) && read_only_dispatch(&call.definitions(), call.root, kind, call.prompt) {
        return None;
    }
    if !lessons_work(call.prompt) {
        return None;
    }
    let tree = call.tree_or_root();
    let ledgers = ledger_files(&tree, &call.frameworks(&tree));
    if ledgers.is_empty() {
        return None;
    }
    let known: Vec<String> = ledgers.iter().flat_map(|f| lesson_ids(f)).collect();
    let found = LESSONS_CHECKED.regex().and_then(|r| r.captures(call.prompt));
    let said = found.as_ref().and_then(|c| c.get(1)).map_or("", |m| jstext::trim(m.as_str()));
    let none_apply = re!(r"(?i)^none apply\b[:\s-]*\S").is_match(said);
    if none_apply || re!(r"\bL-[A-Z]\d+\b").find_iter(said).any(|id| known.iter().any(|k| k == id.as_str())) {
        return None;
    }
    let cited = if said.is_empty() { String::new() } else { format!("   cited: \"{said}\" (no id found in the ledger)") };
    Some(
        [
            "BLOCKED: this brief touches rendering, performance, assets or streaming, and the framework keeps a lessons ledger for that.".to_string(),
            format!("  agent: {}{cited}", if kind.is_empty() { "(default)" } else { kind }),
            String::new(),
            "The ledger holds problems already solved (entity count is CPU cost, merge per cell, pooled uploads, by-concern crates…).".to_string(),
            "Read the headings orient printed, or the ledger itself, and cite the lessons the work applies.".to_string(),
            String::new(),
            "Fix: add [lessons-checked: L-R01, L-S02] (ids from the ledger) to the prompt, or".to_string(),
            "[lessons-checked: none apply: <why>] when none does.".to_string(),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
