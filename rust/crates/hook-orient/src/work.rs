//! Open work (lib/orient/work.mjs): this project's in-flight tickets and the ones stuck `doing`, from the database.

use kit_store::cache::{project_items, Query};
use kit_store::closure_scans::scan_stale_doing_tickets;

use crate::{clip, Ctx};

const INFLIGHT_SHOWN: usize = 5;
const ZOMBIE_IDS_SHOWN: usize = 4;
const LINE_MAX: usize = 120;
const ORIENT_DOING_STALE_MS: f64 = 2.0 * 60.0 * 60.0 * 1000.0;
const MS_PER_HOUR: f64 = 3_600_000.0;

pub fn in_flight(ctx: &mut Ctx) {
    let query = Query { stores: &["tickets"], statuses: &["doing", "review"], ..Query::default() };
    let found = match project_items(&ctx.call.env, &ctx.root, query) {
        Ok(found) => found,
        Err(why) => return ctx.block("--- Open work ---", [format!("  {why}")]),
    };
    if found.is_empty() {
        return;
    }
    let mut rows: Vec<_> = found.into_iter().map(|(item, _)| item).collect();
    rows.sort_by_key(|item| item.status != "doing");
    let key = rows[0].id.split('-').next().unwrap_or("").to_string();
    let mut lines = vec![format!("  in-flight ({key}):")];
    lines.extend(rows.iter().take(INFLIGHT_SHOWN).map(|r| format!("    [{}] {} — {}", r.status, r.id, clip(&r.title, LINE_MAX))));
    if rows.len() > INFLIGHT_SHOWN {
        lines.push(format!("    +{} more in-flight — q open", rows.len() - INFLIGHT_SHOWN));
    }
    ctx.block("--- Open work ---", lines);
}

pub fn zombies(ctx: &mut Ctx) {
    let clock = &ctx.call.clock;
    let Ok(found) = scan_stale_doing_tickets(&ctx.call.env, &ctx.root, ORIENT_DOING_STALE_MS, clock.now_ms, clock.utc_offset_secs) else {
        // The open-work block has already said why the database did not answer.
        return;
    };
    if found.count == 0 {
        return;
    }
    let shown = found.ids.iter().take(ZOMBIE_IDS_SHOWN).cloned().collect::<Vec<_>>().join(", ");
    let more = if found.ids.len() > ZOMBIE_IDS_SHOWN { format!(" +{} more", found.ids.len() - ZOMBIE_IDS_SHOWN) } else { String::new() };
    let hours = (found.oldest_ms / MS_PER_HOUR).round();
    ctx.block(
        &format!("!! ZOMBIE DOING ({}): {shown}{more} — stuck `doing` >{hours}h with no update.", found.count),
        ["   Reconcile: t status <id> todo (if bailed) or review (if done).".to_string()],
    );
}
