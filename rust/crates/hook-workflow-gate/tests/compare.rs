//! The lint beside its JavaScript twin on the same scripts, in one node process.

use std::io::Write;
use std::process::{Command, Stdio};

use hook_workflow_gate::workflow_lint::{has_escape, lint_workflow_script};
use serde_json::{json, Value};

const SCRIPTS: &[&str] = &[
    "",
    "agent()",
    "agent ('a')\nagent\n('b')",
    "x.agent(1); $agent(2); _agent(3); myagent(4); éagent(5)",
    "agent(a, {model:'m', label:'[x]'})",
    "agent(a, {model :'m',label : \"[x]\"})",
    "agent(a, {model:'m', label: name})",
    "agent(a, {model:'m', label: 'x [y]'})",
    "agent(a, {submodel:'m', sublabel:'[x]'})",
    "agent(a, {model\u{feff}:'m', label\u{a0}:\u{2028}'[x]'})",
    "agent(a, {model\u{85}:'m', label\u{85}:'[x]'})",
    "agent(a, {\r\n  model: 'm',\r\n  label: '[x]'\r\n})\r\nagent(b)\r\n",
    "agent(a",
    "agent(`x)",
    "agent(\"abc\\",
    "agent('a\nagent(b)",
    "// it's fine\nagent(a)\n/* \"quoted\" ` */ agent(b)\n/* open agent(c)",
    "`a ${ {b: '}'} } agent(x)` agent(3)",
    "`open é",
    "agent(a, {...o})",
    "agent(...args)",
    "agent(a, {model:'m', label:'[x]', ...o})",
    "const re = /['\"`]/g; agent(a, {model:'m', label:'[x]'})",
    "const n = total / 2; agent(a, {model:'m', label:`[x] ${n / 2}`})",
    "agent(`say agent(x) in ${n} words`, {model:'m', label:'[x]'})",
    "agent(a)\nagent(b)\nagent(c)\nagent(d)\nagent(e)\nagent(f)\nagent(g)\nagent(h)\nagent(i)",
    "[allow-unlabelled-workflow: why] agent(a)",
    "[Allow-Unlabelled-Workflow:x]",
    "[allow-unlabelled-workflow:   ]",
    "[allow-unlabelled-workflow: \n why]",
    "[allow-unlabelled-workflow: ]]",
    "[allow-unlabelled-workflow:\u{85}]",
];

fn javascript(scripts: &[&str]) -> Vec<Value> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lint.mjs");
    let mut child = Command::new("node").arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("node");
    child.stdin.take().expect("stdin").write_all(json!(scripts).to_string().as_bytes()).expect("scripts");
    let done = child.wait_with_output().expect("the lint");
    assert!(done.status.success(), "the JavaScript side failed");
    serde_json::from_slice(&done.stdout).expect("answers")
}

fn rust(script: &str) -> Value {
    let problems: Vec<Value> = lint_workflow_script(script).iter().map(|p| json!({ "line": p.line, "problem": p.problem })).collect();
    json!({ "escape": has_escape(script), "problems": problems })
}

#[test]
fn the_lint_answers_as_the_javascript_does() {
    let expected = javascript(SCRIPTS);
    assert_eq!(expected.len(), SCRIPTS.len());
    for (script, expected) in SCRIPTS.iter().zip(expected) {
        assert_eq!(rust(script), expected, "{script:?}");
    }
}

/// Each listed script is one the Rust refuses more of; everything the JavaScript reports is still reported.
#[test]
fn a_deliberate_difference_only_adds_problems() {
    let listed: Vec<Value> = serde_json::from_str(include_str!("differences.json")).expect("the list");
    let scripts: Vec<&str> = listed.iter().map(|entry| entry["script"].as_str().expect("a script")).collect();
    for (script, javascript) in scripts.iter().zip(javascript(&scripts)) {
        let ours = rust(script);
        let ours = ours["problems"].as_array().expect("problems");
        let theirs = javascript["problems"].as_array().expect("problems");
        assert!(theirs.iter().all(|problem| ours.contains(problem)), "{script:?}");
        assert!(ours.len() > theirs.len(), "{script:?}");
    }
}
