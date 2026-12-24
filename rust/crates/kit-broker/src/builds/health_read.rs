//! What the session hooks say about the broker's self-check (scripts/broker/health-read.mjs): one line per entry of
//! `<target>/broker/health.json`, none when it is absent or unreadable.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

use crate::config::{broker_paths, read_broker_config};
use crate::js_value;

pub fn health_warnings(root: &str, env: &Env) -> Vec<String> {
    let Ok(cfg) = read_broker_config(root, None, env) else { return Vec::new() };
    let file = jspath::join(Style::native(), &[&broker_paths(&cfg).home, "health.json"]);
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else { return Vec::new() };
    // A null entry throws in the JavaScript, which then says nothing at all.
    if list.iter().any(Value::is_null) {
        return Vec::new();
    }
    let field = |entry: &Value, name: &str| entry.get(name).map_or_else(|| "undefined".to_string(), js_value::string);
    list.iter()
        .map(|e| format!("broker {} since {}: {} (likely: {})", field(e, "kind"), field(e, "since"), field(e, "detail"), field(e, "cause")))
        .collect()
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
}
