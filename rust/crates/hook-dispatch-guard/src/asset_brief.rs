//! An asset brief names the real object it is to be modelled from (KIT-D227). One that names none is told so; it
//! refuses nothing.

use serde_json::Value;

use crate::facts::Facts;

pub(crate) const ASSET_BRIEF_CHECK: &str = "asset-brief";
const ASSET_AGENT: &str = "game-asset-artist";
/// Any of these marks an asset job.
const ASSET_JOB: &str = "[job: asset]";
/// Either of these names the object, in lower case.
const NAMED: [&str; 2] = ["[real-object:", "real object:"];

/// None for another job, or a brief that names its object.
pub(crate) fn asset_brief_warning(facts: &Facts) -> Option<String> {
    let kind = facts.input.get("subagent_type").and_then(Value::as_str).unwrap_or("");
    let prompt = facts.prompt.to_lowercase();
    if !(kind.ends_with(ASSET_AGENT) || prompt.contains(ASSET_JOB)) || NAMED.iter().any(|tag| prompt.contains(tag)) {
        return None;
    }
    Some(
        "asset-brief (KIT-D227): this asset brief names no real object. Add `[real-object: <make and model or named building part>; photos: <paths, or to be found first>]`, one object to reach the bar before its family is made."
            .to_string(),
    )
}
