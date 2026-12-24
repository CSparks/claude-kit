//! The landing queue (the reader half of scripts/broker/result.mjs). Writing jobs and results belongs to the daemon
//! and the submit tool, which stay JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use serde_json::Value;

use crate::config::{broker_paths, BrokerConfig};
use crate::js_value;

/// The queued jobs in submission order, measurement jobs left out. A half-written file is skipped.
pub fn list_queue(cfg: &BrokerConfig) -> Vec<Value> {
    let queue = broker_paths(cfg).queue;
    let Ok(entries) = std::fs::read_dir(&queue) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    names
        .iter()
        .filter_map(|name| {
            let bytes = std::fs::read(jspath::join(Style::native(), &[&queue, name])).ok()?;
            serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok()
        })
        .filter(|job| js_value::truthy(Some(job)) && !js_value::truthy(job.get("measure")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::normalize_broker;
    use crate::scratch::Scratch;
    use kit_base::Env;

    #[test]
    fn the_queue_lists_whole_landing_jobs_in_name_order() {
        let dir = Scratch::new("queue");
        let budget = dir.path("budget.json");
        let env = Env::from_pairs([("CLAUDE_KIT_PHYSICAL_CORES", "16"), ("CLAUDE_KIT_BUILD_BUDGET_FILE", budget.as_str())]);
        let cfg = normalize_broker(&dir.root(), &serde_json::json!({}), &env).expect("config");
        assert!(list_queue(&cfg).is_empty());
        dir.write("target/broker/queue/j-2.json", r#"{"id":"j-2"}"#);
        dir.write("target/broker/queue/j-1.json", r#"{"id":"j-1","measure":false}"#);
        dir.write("target/broker/queue/j-3.json", r#"{"id":"j-3","measure":true}"#);
        dir.write("target/broker/queue/j-4.json", r#"{"id":"#);
        dir.write("target/broker/queue/note.txt", "x");
        let ids: Vec<&str> = list_queue(&cfg).iter().filter_map(|j| j["id"].as_str()).map(|s| if s == "j-1" { "j-1" } else { "j-2" }).collect();
        assert_eq!(ids, ["j-1", "j-2"]);
        assert_eq!(list_queue(&cfg).len(), 2);
    }
}
