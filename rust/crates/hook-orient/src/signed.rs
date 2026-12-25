//! Tickets a decision signed that are not built (lib/orient/signed-not-built.mjs). A notice: it starts nothing.

use kit_store::cache::{fronts, Wanted};
use kit_store::tickets::id_utils::compare_ids;

use crate::decision_facts::{scope, unread};
use crate::Ctx;

const SHOWN: usize = 6;
const BUILT: [&str; 3] = ["review", "done", "superseded"];

pub fn section(ctx: &mut Ctx) {
    let wanted = Wanted { stores: &["tickets"], keys: &["signed_by"], ..Wanted::default() };
    let mut found = match fronts(&ctx.call.env, &scope(&ctx.root), &wanted) {
        Ok(found) => found,
        Err(why) => return ctx.out.push(format!("!! signed-not-built tickets: {why}")),
    };
    found.retain(|t| !t.file.contains("/archive/") && !BUILT.contains(&t.status.to_lowercase().as_str()));
    let missed = unread(&found);
    if !missed.is_empty() {
        ctx.out.push(format!("!! signed-not-built list INCOMPLETE: the database has not read the frontmatter of tickets {missed} yet"));
    }
    found.retain(|t| t.fields.is_some());
    if found.is_empty() {
        return;
    }
    found.sort_by(|a, b| compare_ids(&a.id, &b.id));
    ctx.out.push("--- SIGNED, NOT BUILT (tickets a decision signed; a notice, not an instruction: raise them, build nothing unasked) ---".into());
    ctx.out.extend(found.iter().take(SHOWN).map(|t| {
        let status = if t.status.is_empty() { "no status" } else { &t.status };
        format!("  {} [{status}] {} — signed by {}", t.id, t.title, t.field("signed_by"))
    }));
    if found.len() > SHOWN {
        ctx.out.push(format!("  +{} more", found.len() - SHOWN));
    }
    ctx.out.push(String::new());
}
