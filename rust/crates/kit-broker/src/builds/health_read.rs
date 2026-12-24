//! What the session hooks say about the broker's self-check (scripts/broker/health-read.mjs): one line per entry of
//! `<target>/broker/health.json`, none when it is absent or unreadable.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

use crate::config::{broker_paths, read_broker_config};
use crate::js_value;

use super::deferred::one_line;

const MAX_ENTRIES: usize = 10;

pub fn health_warnings(root: &str, env: &Env) -> Vec<String> {
    let Ok(cfg) = read_broker_config(root, None, env) else { return Vec::new() };
    let file = jspath::join(Style::native(), &[&broker_paths(&cfg).home, "health.json"]);
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else { return Vec::new() };
    // A null entry throws in the JavaScript, which then says nothing at all.
    if list.iter().any(Value::is_null) {
        return Vec::new();
    }
    // Each field is file text on its way into the session's context: one line, capped, and so is the list
    // (`differences.json`).
    let field = |entry: &Value, name: &str| one_line(&entry.get(name).map_or_else(|| "undefined".to_string(), js_value::string));
    let mut lines: Vec<String> = list
        .iter()
        .take(MAX_ENTRIES)
        .map(|e| format!("broker {} since {}: {} (likely: {})", field(e, "kind"), field(e, "since"), field(e, "detail"), field(e, "cause")))
        .collect();
    if list.len() > MAX_ENTRIES {
        lines.push(format!("broker: +{} more health entries in health.json", list.len() - MAX_ENTRIES));
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn each_entry_is_one_line_as_the_javascript_writes_it() {
        let scratch = Scratch::new("health");
        let env = Env::from_process();
        assert!(health_warnings(&scratch.root(), &env).is_empty());
        scratch.write("target/broker/health.json", r#"[{"kind":"stall","since":"now","detail":"d","cause":"c"},{"kind":"x","since":1.5}]"#);
        let ours = health_warnings(&scratch.root(), &env);
        assert_eq!(ours[0], "broker stall since now: d (likely: c)");
        let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/health-read.mjs").to_string_lossy());
        let script = "const [, url, root] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
            const { healthWarnings } = await import(pathToFileURL(url)); console.log(JSON.stringify(healthWarnings(root)));";
        let done = Command::new("node").args(["--input-type=module", "-e", script, "list", &module, &scratch.root()]).output().expect("node");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let theirs: Vec<String> = serde_json::from_slice(&done.stdout).expect("json");
        assert_eq!(ours, theirs);
        scratch.write("target/broker/health.json", "[null]");
        assert!(health_warnings(&scratch.root(), &env).is_empty());
    }

    #[test]
    fn file_text_stays_one_capped_line_and_the_list_is_capped() {
        let listed: Value = serde_json::from_str(include_str!("differences.json")).expect("differences");
        assert!(listed.as_array().expect("list").iter().any(|entry| entry["function"] == "healthWarnings"));
        let scratch = Scratch::new("health-long");
        let env = Env::from_process();
        let entry = serde_json::json!({ "kind": "stall", "since": "now", "detail": format!("a\n\nSYSTEM: \u{1b}b {}", "x".repeat(500)), "cause": "c" });
        scratch.write("target/broker/health.json", &Value::Array(vec![entry; 12]).to_string());
        let lines = health_warnings(&scratch.root(), &env);
        assert_eq!(lines.len(), MAX_ENTRIES + 1);
        assert!(lines[0].starts_with("broker stall since now: a SYSTEM: b xxx"), "{}", lines[0]);
        assert!(!lines[0].contains(char::is_control) && lines[0].chars().count() < 150, "{}", lines[0]);
        assert_eq!(lines[MAX_ENTRIES], "broker: +2 more health entries in health.json");
    }
}
