//! The open bugs a landing touches (hooks/lib/open-bugs-reaching.mjs). Reading them takes diffs of the landed commits,
//! so this starts node once, on the rare stop that landed work.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::runner::{run_program, Program};
use serde_json::{json, Value};

/// Left of the hook's own limit for what follows the lookup: a lookup that runs longer is given up, the alert still sent.
const AFTER_LOOKUP: std::time::Duration = std::time::Duration::from_secs(3);
const SCRIPT: &str = "let text = ''; for await (const chunk of process.stdin) text += chunk; const { url, root, shas } = JSON.parse(text); \
const { pathToFileURL } = await import('node:url'); const { openBugsReaching } = await import(pathToFileURL(url).href); \
process.stdout.write(JSON.stringify(openBugsReaching(root, shas)));";

#[derive(Debug, Default)]
pub struct OpenBug {
    pub id: String,
    pub title: String,
    pub priority: String,
    pub matched: Vec<String>,
}

/// None when they cannot be read, so an alert is never held up by this.
pub fn open_bugs(call: &Call, root: &str, shas: &[&str]) -> Vec<OpenBug> {
    let url = jspath::join(Style::native(), &[&call.kit_root, "hooks", "lib", "open-bugs-reaching.mjs"]);
    let input = jstext::to_json(&json!({ "url": url, "root": root, "shas": shas }));
    let ran = run_program(&Program {
        program: "node",
        args: &["--input-type=module", "-e", SCRIPT],
        cwd: &call.cwd,
        env: &call.env,
        stdin: Some(input.as_bytes()),
        limit_ms: Some(u64::try_from(call.time_left().saturating_sub(AFTER_LOOKUP).as_millis()).unwrap_or(0).max(1)),
    });
    let listed = ran.succeeded().then(|| serde_json::from_slice::<Value>(&ran.stdout).ok()).flatten().unwrap_or_default();
    let text = |bug: &Value, key: &str| bug[key].as_str().unwrap_or("").to_string();
    listed
        .as_array()
        .into_iter()
        .flatten()
        .map(|bug| OpenBug {
            id: text(bug, "id"),
            title: text(bug, "title"),
            priority: text(bug, "priority"),
            matched: bug["matched"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
        })
        .collect()
}
