//! A gate's process-failure filing. The ticket commands stay JavaScript (scripts/kit-bug.mjs), so this starts node
//! once, on the rare path where a gate has already decided to block or report. A dry run files nothing.

use hook_core::Call;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::runner::{run_program, Program};
use serde_json::{json, Value};

const FILING_LIMIT_MS: u64 = 10_000;
/// What the script says when it files nothing.
const NOT_FILED: &str = "Nothing was filed in the kit store.";
const SCRIPT: &str = "const [url] = process.argv.slice(1); let text = ''; for await (const chunk of process.stdin) text += chunk; \
const { pathToFileURL } = await import('node:url'); const { fileProcessFailure } = await import(pathToFileURL(url).href); \
process.stdout.write(fileProcessFailure(JSON.parse(text)).note);";

/// Files the failure as `fileProcessFailure` does and gives the sentence the gate prints about it. `filing` holds its
/// arguments: gate, sessionId, title, detail, project, recurrence.
pub fn file_process_failure(call: &Call, filing: Value) -> String {
    if is_gate_dry_run(&call.env) {
        return NOT_FILED.to_string();
    }
    let script = jspath::join(Style::native(), &[&call.kit_root, "scripts", "kit-bug.mjs"]);
    let input = jstext::to_json(&filing);
    let ran = run_program(&Program {
        program: "node",
        args: &["--input-type=module", "-e", SCRIPT, &script],
        cwd: &call.cwd,
        env: &call.env,
        stdin: Some(input.as_bytes()),
        limit_ms: Some(FILING_LIMIT_MS),
    });
    let note = String::from_utf8_lossy(&ran.stdout).into_owned();
    if ran.succeeded() && !note.is_empty() {
        note
    } else {
        NOT_FILED.to_string()
    }
}

/// The arguments of one filing.
pub fn filing(gate: &str, session: Option<&str>, title: String, detail: String, project: &str) -> Value {
    json!({ "gate": gate, "sessionId": session, "title": title, "detail": detail, "project": project })
}
