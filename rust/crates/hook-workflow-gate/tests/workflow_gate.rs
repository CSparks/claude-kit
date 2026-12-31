//! The Workflow cases of hooks/panel-rows.test.mjs.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use hook_workflow_gate::workflow_lint::{has_escape, lint_workflow_script, MAX_NESTING};
use hook_workflow_gate::CHECK;
use serde_json::{json, Value};

const BAD: &str = "export const meta = { name: 'x', description: 'y' }\nconst a = await agent('find it')\nconst b = await agent('judge it', { model: 'opus' })\n";
const GOOD: &str = "export const meta = { name: 'x', description: 'y' }\nconst a = await agent('say agent(x) in a prompt', { model: 'sonnet', label: '[Sonnet 5.5] find' })\n// agent('commented out')\n";

fn run(input: Value, cwd: &str) -> Answer {
    TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Workflow", "tool_input": input }))
        .cwd(cwd)
        .run(CHECK)
        .expect("the check runs")
}

#[test]
fn a_missing_model_and_a_missing_label_are_both_named() {
    let problems = lint_workflow_script(BAD);
    assert_eq!(problems.len(), 2);
    assert!(problems[0].problem.contains("model"));
}

#[test]
fn labelled_calls_pass_and_a_string_or_comment_holds_no_call() {
    assert_eq!(lint_workflow_script(GOOD), []);
    assert_eq!(lint_workflow_script("agent(p, { model: 'opus', label: `[Opus 5.5] ${i}` })"), []);
}

#[test]
fn options_chosen_between_must_each_be_labelled() {
    let call = |second: &str| lint_workflow_script(&format!("agent(p, deep ? {{ model: 'opus', label: '[Opus 5.5] a' }} : {{ {second} }})"));
    assert_eq!(call("model: 'haiku', label: '[Haiku 4.5] b'"), []);
    assert_eq!(call("model: 'haiku'").len(), 1);
    assert_eq!(call("").len(), 1);
    assert_eq!(lint_workflow_script("agent(p, given || { model: 'opus', label: '[Opus 5.5] a' })"), []);
}

#[test]
fn spread_options_are_flagged() {
    assert_eq!(lint_workflow_script("agent(p, { ...opts })").len(), 1);
}

#[test]
fn an_unlabelled_script_is_refused_naming_the_lines() {
    let refusal = run(json!({ "script": BAD }), "/repo").refusal.expect("a refusal");
    assert!(refusal.starts_with("BLOCKED: Workflow script has unlabelled agent() calls (KIT-T461)."));
    assert!(refusal.contains("  line 2: ") && refusal.contains("  line 3: ") && refusal.contains("BLOCK TRIAGE"), "{refusal}");
    assert!(!refusal.contains("more\n"));
}

#[test]
fn only_eight_problems_are_shown() {
    let refusal = run(json!({ "script": "agent(a)\n".repeat(11) }), "/repo").refusal.expect("a refusal");
    assert!(refusal.contains("  line 8: ") && !refusal.contains("  line 9: ") && refusal.contains("\n  ... and 3 more\n"), "{refusal}");
}

#[test]
fn a_labelled_script_and_the_escape_token_pass_silently() {
    assert_eq!(run(json!({ "script": GOOD }), "/repo"), Answer::pass());
    let escaped = format!("// [allow-unlabelled-workflow: probe]\n{BAD}");
    assert_eq!(run(json!({ "script": escaped }), "/repo"), Answer::pass());
    assert!(has_escape("[ALLOW-UNLABELLED-WORKFLOW:\u{a0}why]"));
    assert!(!has_escape("[allow-unlabelled-workflow: ]") && !has_escape("[allow-unlabelled-workflow:\u{feff}]"));
    assert_eq!(run(json!({ "script": "" }), "/repo"), Answer::pass());
}

#[test]
fn a_script_file_is_linted_and_an_unreadable_one_passes() {
    let dir = TempDir::new("workflow-gate");
    dir.write("wf.js", BAD);
    let cwd = dir.path("");
    assert!(run(json!({ "scriptPath": dir.path("wf.js") }), &cwd).is_refusal());
    assert!(run(json!({ "scriptPath": "wf.js" }), &cwd).is_refusal());
    assert_eq!(run(json!({ "scriptPath": "gone.js" }), &cwd), Answer::pass());
    assert_eq!(run(json!({ "scriptPath": "" }), &cwd), Answer::pass());
}

#[test]
fn templates_nested_past_reading_are_refused_and_break_nothing() {
    let endless = "`${".repeat(100_000);
    assert!(!lint_workflow_script(&endless).is_empty());
    let closed = format!("{}1{}", "`${".repeat(MAX_NESTING + 1), "}`".repeat(MAX_NESTING + 1));
    let problems = lint_workflow_script(&closed);
    assert!(problems.len() == 1 && problems[0].problem.starts_with("template literals nest too deep"), "{problems:?}");
    let within = format!("{}1{}", "`${".repeat(MAX_NESTING), "}`".repeat(MAX_NESTING));
    assert_eq!(lint_workflow_script(&within), []);
}

const TAGGED: &str = "{ model: 'm', label: '[x]' }";

#[test]
fn a_file_is_linted_beside_an_inline_script() {
    let dir = TempDir::new("workflow-both");
    dir.write("bad.js", BAD);
    dir.write("good.js", GOOD);
    let cwd = dir.path("");
    let refused = run(json!({ "script": GOOD, "scriptPath": "bad.js" }), &cwd).refusal.expect("the file is read");
    assert!(refused.contains("  line 2: "), "{refused}");
    assert!(run(json!({ "script": BAD, "scriptPath": "good.js" }), &cwd).is_refusal());
    let escaped = format!("// [allow-unlabelled-workflow: probe]\n{GOOD}");
    assert!(run(json!({ "script": escaped, "scriptPath": "bad.js" }), &cwd).is_refusal());
    assert_eq!(run(json!({ "script": GOOD, "scriptPath": "good.js" }), &cwd), Answer::pass());
}

#[test]
fn a_key_of_a_nested_call_object_or_template_is_not_the_calls_own() {
    for script in [
        format!("agent(build(agent(a, {TAGGED})))"),
        "agent(a, { schema: { model: 'm', label: '[x]' } })".to_string(),
        "agent({ model: 'm', label: '[x]' })".to_string(),
        "agent(a, { note: x ? model : y, label: '[x]' })".to_string(),
        format!("agent(`${{ f({TAGGED}) }}`)"),
    ] {
        assert!(!lint_workflow_script(&script).is_empty(), "{script}");
    }
    for script in [
        "agent(a, { schema: { type: 'object' }, model: 'm', label: `[x] ${i}` })",
        "agent(build({ a, b }), {\n  // the family\n  model: 'm',\n  /* row */ label: '[x]',\n})",
    ] {
        assert_eq!(lint_workflow_script(script), [], "{script}");
    }
}

#[test]
fn a_comment_does_not_hide_a_call() {
    assert_eq!(lint_workflow_script("await agent/* x */(a)").len(), 1);
    assert_eq!(lint_workflow_script("await /* x */agent(a)").len(), 1);
    assert_eq!(lint_workflow_script(&format!("/* agent(a) */\n// agent(b)\nagent/* x */(c, {TAGGED})")), []);
}

#[test]
fn what_never_closes_is_reported_and_what_closes_is_not() {
    for script in ["const a = `open", "const a = 'open\n", "/* open", "`${ x }` + `"] {
        assert_eq!(lint_workflow_script(script).len(), 1, "{script:?}");
    }
    assert_eq!(lint_workflow_script("const a = 'one\\\r\ntwo' + `\nthree` + \"it's\" // don't"), []);
}

#[test]
fn a_regex_after_a_statement_head_opens_no_string() {
    for head in ["if (x)", "while (f(x))", "for (const a of b)", "for await (const a of b)", "with (x)"] {
        assert_eq!(lint_workflow_script(&format!("{head} /'/.test(s)\nagent(a, {TAGGED})")), [], "{head}");
    }
    assert_eq!(lint_workflow_script(&format!("const n = (a + b) / 2 / c\nagent(a, {TAGGED})")), []);
    // The JavaScript reads the backtick as a template that swallows the call.
    assert_eq!(lint_workflow_script("if (x) /`/.test(s)\nagent(a)").len(), 1);
}

#[test]
fn a_network_or_device_path_is_refused_and_a_local_one_is_not() {
    let dir = TempDir::new("workflow-far");
    let cwd = dir.path("");
    let of_this_system: &[&str] = if cfg!(windows) { &[r"\\server\share\wf.js", r"\??\UNC\server\share\wf.js", r"D:\a\NUL", "con", "COM1:"] } else { &["/dev/zero"] };
    for path in ["//server/share/wf.js", "//./pipe/x"].iter().chain(of_this_system) {
        let refused = run(json!({ "scriptPath": path }), &cwd).refusal.expect("a refusal");
        assert!(refused.starts_with("BLOCKED: Workflow scriptPath is a network or device path"), "{path}: {refused}");
    }
    dir.write("folder/x.js", GOOD);
    for none in ["scripts/console.js", "folder"] {
        assert_eq!(run(json!({ "scriptPath": none }), &cwd), Answer::pass(), "{none}");
    }
}

/// Another program holds the file so that nobody else may read it.
#[cfg(windows)]
#[test]
fn a_file_that_is_there_and_does_not_open_is_refused() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TempDir::new("workflow-held");
    dir.write("held.js", GOOD);
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.path("held.js")).expect("held");
    let refused = run(json!({ "scriptPath": "held.js" }), &dir.path("")).refusal.expect("a refusal");
    assert!(refused.contains("a file that did not open"), "{refused}");
    drop(held);
    assert_eq!(run(json!({ "scriptPath": "held.js" }), &dir.path("")), Answer::pass());
}

#[test]
fn a_run_by_name_passes_with_a_notice() {
    let answer = run(json!({ "name": "saved" }), "/repo");
    assert!(!answer.is_refusal() && answer.warnings.contains("not linted"));
}
