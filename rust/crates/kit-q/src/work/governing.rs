//! `q governing <path…>`: the open tickets and standing decisions that govern files; `q drift`: those that name a file the
//! project does not have (scripts/q-governing.mjs).

use std::sync::LazyLock;

use kit_base::jspath::Style;
use kit_base::jstext::cmp_utf16;
use kit_base::local_path::is_local;
use kit_store::governs::{covers, norm};
use kit_store::js::regex;
use regex::Regex;
use serde_json::{json, Value};

use super::scan::{in_order, items, Scanned};
use super::{Asked, MORE};
use crate::ctx::{exists, join};

/// Where a project keeps a part it retired but still shows. Any one of them is enough.
const RETIRED_FOLDERS: [&str; 4] = ["legacy", "frozen", "src/legacy", "src/frozen"];
/// The text of an item that says a part is retired as the product, close together so that a chance word does not count.
static RETIRES: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\b(retir\w+|frozen|freeze|legacy|deprecat\w+)\b[^.\n]{0,40}?\b(as[ -](?:the[ ]+)?(?:truth|product|oracle|example)|truth|product[ ]+(?:sim|path|truth)|example|oracle)\b")
});

/// What of an item covers one of the files, each once.
fn hits(item: &Scanned, files: &[String]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for pattern in item.files.iter().chain(&item.paths).filter(|pattern| files.iter().any(|file| covers(pattern, file))) {
        if !found.contains(pattern) {
            found.push(pattern.clone());
        }
    }
    let word = item.scope_word.to_lowercase();
    if !word.is_empty() && files.iter().any(|file| file.to_lowercase().contains(&word)) {
        found.push(format!("scope:{}", item.scope_word));
    }
    found
}

pub fn governing(asked: &Asked) -> Value {
    let files: Vec<String> = asked.args.iter().map(|path| norm(path)).filter(|path| !path.is_empty()).collect();
    let items = items(asked.root);
    let row = |item: &Scanned| {
        let matched = hits(item, &files);
        let more = if item.has_long_title() { MORE } else { item.more() };
        let row = &item.row;
        (!matched.is_empty()).then(|| json!({ "id": row.id, "store": row.store, "status": row.status, "matched": matched.join(","), "summary": item.gist(), "more": more }))
    };
    in_order(items.iter().filter(|item| item.is_in_force()).filter_map(|item| Some((item, row(item)?))).collect())
}

pub fn drift(asked: &Asked) -> Value {
    let is_there = |path: &str| {
        let full = join(&[asked.root, path]);
        is_local(&full, Style::native()) && exists(&full)
    };
    let keeps_retired = RETIRED_FOLDERS.iter().any(|folder| is_there(folder));
    let items = items(asked.root);
    let row = |item: &Scanned| {
        let mut absent: Vec<String> = item.files.iter().map(|file| norm(file)).filter(|file| !file.is_empty() && !file.contains('*') && !is_there(file)).collect();
        let mut reasons: Vec<&str> = Vec::new();
        reasons.extend((!absent.is_empty()).then_some("declared-target-absent"));
        if !keeps_retired && RETIRES.is_match(&item.row.body) {
            absent.extend(RETIRED_FOLDERS.map(str::to_string));
            reasons.push("unrealized-separation");
        }
        absent.sort_by(|a, b| cmp_utf16(a, b));
        absent.dedup();
        let row = &item.row;
        (!absent.is_empty()).then(|| {
            json!({ "id": row.id, "store": row.store, "status": row.status, "reason": reasons.join("+"), "absent": absent.join(","), "summary": item.gist(), "more": item.more() })
        })
    };
    in_order(items.iter().filter(|item| item.is_in_force()).filter_map(|item| Some((item, row(item)?))).collect())
}
