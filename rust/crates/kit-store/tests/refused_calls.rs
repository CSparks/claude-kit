//! Which calls a transcript shows as refused by a hook, on rows as Claude Code 2.1.358 wrote them, against the JavaScript.
//! Starts one program, node, with a time limit.

use std::collections::HashSet;
use std::path::Path;

use kit_base::runner::{run_program, Program};
use kit_base::Env;
use kit_store::dispatch::turn_text::turn_calls;
use serde_json::{json, Value};

const REFUSED: &str = r#"{"parentUuid":"347e9e16-ad14-4af4-ba99-3b3d451b2bc5","isSidechain":false,"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"<tool_use_error>BLOCKED: a test refusal (id: refusal-shape)</tool_use_error>","is_error":true,"tool_use_id":"refused"}]},"timestamp":"2026-12-25T08:09:52.685Z","toolUseResult":"Error: BLOCKED: a test refusal (id: refusal-shape)","toolDenialKind":"permission-rule","userType":"external","version":"2.1.358"}"#;
const STREAMED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"<tool_use_error>refused by the service</tool_use_error>","is_error":true,"tool_use_id":"streamed"}]},"parent_tool_use_id":null,"timestamp":"2026-12-24T18:03:14.168Z","tool_use_result":"Error: refused by the service","tool_result_meta":[{"id":"streamed","non_execution_kind":"permission-rule"}]}"#;
const OWN_ERROR: &str = r#"{"parentUuid":"58059066-f1ac-4aee-8829-34a4261ddfa8","isSidechain":false,"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"<tool_use_error>String to replace not found in file.\nString: BLOCKED</tool_use_error>","is_error":true,"tool_use_id":"own"}]},"timestamp":"2026-12-25T08:09:53.708Z","toolUseResult":"Error: String to replace not found in file.\nString: BLOCKED","toolResultFileRefusal":{"reason":"text_not_found"},"userType":"external","version":"2.1.358"}"#;

/// The answers to one call each, and whether that call was refused.
fn answers() -> Vec<(&'static str, String, bool)> {
    let copied = |id: &str, text: &str| json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "content": text }] } }).to_string();
    let denied_by = |id: &str, kind: &str| {
        json!({ "type": "user", "toolUseResult": "Error: x", "toolDenialKind": kind,
                "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "content": "<tool_use_error>x</tool_use_error>" }] } })
        .to_string()
    };
    vec![
        ("refused", REFUSED.to_string(), true),
        ("streamed", STREAMED.to_string(), true),
        ("own", OWN_ERROR.to_string(), false),
        ("command", copied("command", "PreToolUse:Agent hook error: [node x.mjs]: BLOCKED: no tag"), true),
        ("copied", copied("copied", "<tool_use_error>\nBLOCKED: no tag (id: dispatch-guard)</tool_use_error>"), true),
        ("copied-own", copied("copied-own", "<tool_use_error>String to replace not found in file.\nString: BLOCKED</tool_use_error>"), false),
        ("cancelled", denied_by("cancelled", "cancelled"), false),
        ("quoted", copied("quoted", "a file that says <tool_use_error>BLOCKED</tool_use_error>"), false),
    ]
}

#[test]
fn a_refusal_of_either_form_is_denied_and_no_other_error_is() {
    let call = |id: &str| json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": id, "name": "Agent", "input": {} }] } }).to_string();
    let mut lines = vec![json!({ "type": "user", "message": { "content": "go" } }).to_string()];
    let wanted: Vec<Value> = answers().iter().map(|(id, _, denied)| json!([id, denied])).collect();
    for (id, answer, _) in answers() {
        lines.extend([call(id), answer]);
    }
    let file = std::env::temp_dir().join(format!("refused-calls-{}.jsonl", std::process::id())).to_string_lossy().replace('\\', "/");
    std::fs::write(&file, lines.join("\n")).expect("written");

    let ours = turn_calls(&file, &HashSet::from(["Agent"])).expect("readable");
    let ours: Vec<Value> = ours.iter().map(|call| json!([call.id, call.denied])).collect();
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let script = "const { turnCalls } = await import('./hooks/lib/turn-text.mjs'); \
                  process.stdout.write(JSON.stringify(turnCalls(process.argv[1], new Set(['Agent'])).map((c) => [c.id, c.denied])));";
    let kit = kit.to_string_lossy();
    let args = ["--input-type=module", "-e", script, &file];
    let run = run_program(&Program { program: "node", args: &args, cwd: &kit, env: &Env::from_process(), stdin: None, limit_ms: Some(20_000) });
    let _ = std::fs::remove_file(&file);
    assert_eq!(ours, wanted);
    let theirs: Vec<Value> = serde_json::from_slice(&run.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&run.stderr)));
    assert_eq!(theirs, wanted);
}
