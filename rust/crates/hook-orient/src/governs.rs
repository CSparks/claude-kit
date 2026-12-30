//! How many open tickets and decisions govern the files being changed (`governing` of scripts/q-governing.mjs).

use kit_store::cache::{fronts, Front, Wanted};
use kit_store::governs::norm;

pub use kit_store::governs::covers;

use crate::decision_facts::scope;
use crate::Ctx;

fn governs(item: &Front, files: &[&String]) -> bool {
    let scope = item.field("scope").to_lowercase();
    item.list("files").iter().chain(&item.list("paths")).any(|pattern| files.iter().any(|file| covers(pattern, file)))
        || (!scope.is_empty() && files.iter().any(|file| norm(file).to_lowercase().contains(&scope)))
}

/// True for a path whose last part ends in `.` and letters or digits.
fn is_file(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, end)| !end.is_empty() && end.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn section(ctx: &mut Ctx) {
    let files: Vec<&String> = ctx.changed.iter().filter(|path| is_file(path)).collect();
    if files.is_empty() {
        return;
    }
    let wanted = Wanted { keys: &["files", "paths", "scope"], in_force: true, ..Wanted::default() };
    let line = match fronts(&ctx.call.env, &scope(&ctx.root), &wanted) {
        Err(why) => format!("!! items governing the changed files: {why}"),
        Ok(found) => {
            let count = found.iter().filter(|item| governs(item, &files) && !ctx.shown_decisions.contains(&item.id)).count();
            let unread = found.iter().filter(|item| item.fields.is_none()).count();
            let missed = if unread > 0 { format!(" ({unread} more not judged: the database has not read their frontmatter yet)") } else { String::new() };
            if count == 0 && unread == 0 {
                return;
            }
            format!("--- GOVERNS what you're touching: {count} item(s) — q governing <path> to inspect{missed} ---")
        }
    };
    ctx.out.push(String::new());
    ctx.out.push(line);
}
