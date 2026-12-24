//! How long a lane's oldest queued job has waited (scripts/broker/queue-age.mjs). The job id carries its submit time.

use kit_base::jstext;
use serde_json::Value;

use crate::config::BrokerConfig;
use crate::js_value;
use crate::result::list_queue;

use super::stats::submitted_at;

const MS_PER_MIN: f64 = 60_000.0;

/// Whole minutes, rounded as `Math.round` rounds.
pub fn age_minutes(ms: f64) -> String {
    jstext::number_text((ms / MS_PER_MIN + 0.5).floor())
}

/// Milliseconds the oldest queued job has waited, None for an empty queue.
pub fn oldest_queued_ms(cfg: &BrokerConfig, now_ms: i64) -> Option<f64> {
    list_queue(cfg)
        .iter()
        .map(|job| submitted_at(&job.get("id").map_or_else(|| "undefined".to_string(), |id: &Value| js_value::string(id))))
        .filter(|at| at.is_finite())
        .reduce(f64::min)
        .map(|oldest| now_ms as f64 - oldest)
}
