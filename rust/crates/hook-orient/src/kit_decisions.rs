//! The kit's decisions of the last days, which bind every project (scripts/kit-decisions.mjs).

use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_store::tickets::js_text::locale_compare;
use kit_store::tickets::kit_bugs::kit_store_root;

use crate::decision_facts::{decisions, unread};
use crate::{clip, Ctx};

const DAYS: i64 = 3;
const MS_PER_DAY: i64 = 86_400_000;
const TITLE_CLIP: usize = 80;
const SHOWN: usize = 3;

pub fn section(ctx: &mut Ctx) {
    let env = &ctx.call.env;
    let Some(kit) = kit_store_root(env) else { return };
    let whole = |path: &str| jspath::resolve(Style::native(), path, &[]);
    if whole(&kit) == whole(&ctx.root) {
        return;
    }
    let title = format!("--- Kit decisions, last {DAYS} d (bind every project) ---");
    let all = decisions(env, &kit);
    let found = match all.as_ref() {
        Ok(found) => found,
        Err(why) => return ctx.block(&title, [format!("  {why}")]),
    };
    let clock = &ctx.call.clock;
    let recent = |date: &str| date_parse(date, clock.utc_offset_secs).is_some_and(|at| clock.now_ms - at <= DAYS * MS_PER_DAY);
    let mut rows: Vec<_> = found.iter().filter(|d| recent(d.field("date"))).collect();
    rows.sort_by(|a, b| locale_compare(&a.id, &b.id));
    let mut lines: Vec<String> =
        rows[rows.len().saturating_sub(SHOWN)..].iter().map(|d| format!("  {} — {}", d.id, clip(&d.title, TITLE_CLIP))).collect();
    let missed = unread(found);
    if !missed.is_empty() {
        lines.push(format!("  not judged, their frontmatter is not in the database yet: {missed}"));
    }
    if !lines.is_empty() {
        ctx.block(&title, lines);
    }
}
