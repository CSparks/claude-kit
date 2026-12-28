//! A ruling captured this turn holds the stop once until it is recorded; an older one warns (hooks/lib/ruling-stop.mjs).

use hook_core::Call;
use hook_reply_rules::stop::or_empty;
use kit_base::identity::resolve_user;
use kit_store::cache::Unavailable;
use kit_store::dispatch::framework_scope::is_framework_store;
use kit_store::dispatch::inbox_rulings::{unpromoted_rulings, Ruling};
use kit_store::dispatch::ruling_messages::{overdue_block, stale_warning, stop_block};
use kit_store::frameworks::block_once::{clear_sighting, first_sighting};
use kit_store::frameworks::q_inbox::CONFIRMATION_DAYS;
use kit_store::registry::{read_registry, registry_path};

const SKEW_MS: f64 = 1500.0;
const STAMP_GRANULARITY_MS: f64 = 60_000.0;

pub fn unpromoted(call: &Call, root: &str) -> Result<Vec<Ruling>, Unavailable> {
    let registry = read_registry(&registry_path(&call.env));
    let user = resolve_user(&call.env, registry.user.as_str());
    or_empty(&call.env, root, unpromoted_rulings(&call.env, root, call.clock.now_ms, &user))
}

#[derive(Debug, Default)]
pub struct RulingStop {
    pub block: String,
    pub warn: String,
}

pub fn at_stop(call: &Call, root: &str, turn_start_ms: i64, stop_active: bool) -> Result<RulingStop, Unavailable> {
    let start = turn_start_ms as f64;
    // The file time moves on a pull and the name's stamp does not: a note is fresh only when both say this turn.
    let this_turn = |r: &Ruling| turn_start_ms != 0 && r.written_ms >= start - SKEW_MS && (r.captured_ms.is_nan() || r.captured_ms >= start - STAMP_GRANULARITY_MS);
    let (fresh, old): (Vec<Ruling>, Vec<Ruling>) = unpromoted(call, root)?.into_iter().partition(this_turn);
    let scope = format!("rulings:{root}");
    if fresh.is_empty() {
        clear_sighting(&scope, &call.env);
    }
    let ids: Vec<&str> = fresh.iter().map(|r| r.id.as_str()).collect();
    let fresh_block = if !fresh.is_empty() && !stop_active && first_sighting(&scope, &ids.join(","), &call.env) { stop_block(&fresh) } else { String::new() };
    let framework = !stop_active && is_framework_store(root, &read_registry(&registry_path(&call.env)), &call.env);
    let (overdue, resting): (Vec<Ruling>, Vec<Ruling>) = old.into_iter().partition(|r| framework && r.days.is_some_and(|days| days >= CONFIRMATION_DAYS));
    let overdue_text = if overdue.is_empty() { String::new() } else { overdue_block(&overdue, CONFIRMATION_DAYS as u64) };
    Ok(RulingStop {
        block: [fresh_block, overdue_text].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n"),
        warn: if resting.is_empty() { String::new() } else { stale_warning(&resting) },
    })
}
