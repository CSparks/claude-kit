//! Decisions a day old or more that name neither the ticket that builds them nor why they need none
//! (lib/orient/ruled-not-built.mjs). Only those written with an `implemented_by:` line count.

use kit_base::iso_time::date_parse;
use kit_store::cache::Front;

use crate::decision_facts::decisions;
use crate::Ctx;

const SHOWN: usize = 8;
const MS_PER_DAY: i64 = 86_400_000;
const SETTLED: [&str; 4] = ["supersed", "reject", "retired", "withdrawn"];

fn age_days(decision: &Front, now: i64) -> Option<i64> {
    let status = decision.status.to_lowercase();
    let waits = decision.given("implemented_by") == Some("")
        && decision.field("no_work").is_empty()
        && decision.field("promoted").is_empty()
        && !SETTLED.iter().any(|word| status.contains(word));
    let written = date_parse(&format!("{}T00:00:00Z", decision.field("date")), 0)?;
    Some((now - written).div_euclid(MS_PER_DAY)).filter(|days| waits && *days >= 1)
}

pub fn section(ctx: &mut Ctx) {
    let all = decisions(&ctx.call.env, &ctx.root);
    let now = ctx.call.clock.now_ms;
    let mut found: Vec<(i64, &Front)> = all.iter().flatten().filter_map(|d| Some((age_days(d, now)?, d))).collect();
    if found.is_empty() {
        return;
    }
    found.sort_by_key(|(days, _)| std::cmp::Reverse(*days));
    ctx.out.push("--- RULED, NOT BUILT (decisions with no implementing ticket and no \"no work\" note; build or close each) ---".into());
    ctx.out.extend(found.iter().take(SHOWN).map(|(days, d)| format!("  {} ({days}d) {}", d.id, d.title)));
    if found.len() > SHOWN {
        ctx.out.push(format!("  +{} more", found.len() - SHOWN));
    }
    ctx.out.push("  Build each: t new <type> \"<title>\", then t revise <id> --ticket <ticket>. Nothing to build: t revise <id> --no-work \"<why>\".".into());
    ctx.out.push(String::new());
}
