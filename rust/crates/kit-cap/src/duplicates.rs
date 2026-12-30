//! The open tickets that share words with a capture, of its store and of the framework's (scripts/cap-dedup.mjs). Only a hint:
//! nothing is refused for it. The files are read, so another session's lock on the database holds nothing up.

use std::collections::HashSet;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::cache::parse::body_of;
use kit_store::cache::similar::{terms, HITS};
use kit_store::command::Call;
use kit_store::questions::js::utf16_len;
use kit_store::questions::q_framework::framework_stores;
use kit_store::tickets::frontmatter::{field, frontmatter_block};
use kit_store::tickets::id_utils::{compare_ids, read_id_config};
use kit_t::lapsed::{self, Ticket};

use crate::join;

const LISTED: usize = 5;
const LEAST_UNITS: usize = 3;

struct Hit {
    id: String,
    status: String,
    title: String,
    shared: usize,
}

fn hit(ticket: &Ticket, wanted: &HashSet<String>) -> Option<Hit> {
    let front = frontmatter_block(&ticket.text);
    let status = field(front, "status");
    if ticket.is_archived || status == "superseded" {
        return None;
    }
    let title = field(front, "title");
    let text = format!("{title} {}", body_of(&ticket.text, front));
    let shared = terms(&text).into_iter().filter(|word| wanted.contains(word)).collect::<HashSet<_>>().len();
    let id = Some(field(front, "id")).filter(|id| !id.is_empty()).unwrap_or_else(|| ticket.file.clone());
    (shared > 0).then_some(Hit { id, status, title, shared })
}

/// The lines under a receipt that name the likeliest of them; `apart` are left out.
pub fn lines(call: &Call, ai: &str, text: &str, apart: &[String], own: Vec<Ticket>) -> Vec<String> {
    if utf16_len(trim(text)) < LEAST_UNITS || read_id_config(Path::new(ai)).key.is_empty() {
        return Vec::new();
    }
    let root = jspath::dirname(Style::native(), ai);
    let frameworks = framework_stores(&root, &join(&[&call.kit_root, "frameworks"]), &call.env);
    let theirs = frameworks.iter().flat_map(|store| lapsed::tickets(&store.ai_dir, false));
    let wanted: HashSet<String> = terms(text).into_iter().collect();
    let mut hits: Vec<Hit> = own.into_iter().chain(theirs).filter_map(|ticket| hit(&ticket, &wanted)).collect();
    hits.sort_by(|a, b| b.shared.cmp(&a.shared).then_with(|| compare_ids(&a.id, &b.id)));
    hits.truncate(HITS);
    hits.retain(|hit| !apart.contains(&hit.id));
    if hits.is_empty() {
        return Vec::new();
    }
    let many = if hits.len() > 1 { "s" } else { "" };
    let head = format!("  possible duplicate{many} (the capture is filed, not refused; link or supersede if one is the same work):");
    std::iter::once(head).chain(hits.iter().take(LISTED).map(|hit| format!("    {} [{}] {}", hit.id, hit.status, hit.title))).collect()
}
