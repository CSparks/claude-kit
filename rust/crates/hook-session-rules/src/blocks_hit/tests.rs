use hook_core::testing::TempDir;
use serde_json::{json, Value};

use super::*;

const REFUSAL: &str = "PreToolUse:Bash hook error: [node \"kit/hooks/compat-run.mjs\" query-gate.mjs]: \nBLOCKED: a line-range read of a named file with a shell text tool (Read shows any line range of it).\n  head -60\nTo exclude from this check (id: one-file-search) — add ONE:";

fn row(kind: &str, content: Value) -> String {
    json!({ "type": kind, "message": { "role": kind, "content": content } }).to_string()
}

fn handback(message: &str) -> String {
    row("assistant", json!([{ "type": "tool_use", "id": "h1", "name": "SubagentHandback", "input": { "message": message } }]))
}

fn text(said: &str) -> String {
    row("assistant", json!([{ "type": "text", "text": said }]))
}

fn result(id: &str, content: &str) -> String {
    row("user", json!([{ "type": "tool_result", "tool_use_id": id, "content": content }]))
}

/// The row Claude Code saves for a call that did not run, with the kind of denial it names.
fn through_the_module(said: &str, kind: Option<&str>) -> String {
    let block = json!({ "type": "tool_result", "content": format!("<tool_use_error>{said}</tool_use_error>"), "is_error": true, "tool_use_id": "m1" });
    let mut row = json!({ "type": "user", "message": { "role": "user", "content": [block] }, "toolUseResult": format!("Error: {said}") });
    if let Some(kind) = kind {
        row["toolDenialKind"] = json!(kind);
    }
    row.to_string()
}

fn blocked_run(finish: &[String]) -> Vec<String> {
    let mut rows = vec![row("user", json!("Plan the sign port.")), result("t1", REFUSAL), result("t2", "fn main() {}")];
    rows.extend_from_slice(finish);
    rows
}

fn moved_shell() -> Vec<String> {
    vec![
        row("assistant", json!([{ "type": "tool_use", "id": "b1", "name": "Bash", "input": { "command": "python run.py" } }])),
        result("b1", "Command did not complete within its 175s timeout and was moved to the background (ID: bgglebu3p). You will be notified when it completes."),
    ]
}

/// Transcripts covering a hand-back, refused duplicates, plain texts, waiting turns and no block at all.
fn transcripts(dir: &TempDir) -> Vec<String> {
    let contract = row("user", json!("<system-reminder>Your final report is delivered through SubagentHandback.</system-reminder>"));
    let finished = row("user", json!("<task-notification>\n<task-id>bgglebu3p</task-id>\n<status>completed</status>\n</task-notification>"));
    let waiting: Vec<String> = [vec![contract.clone()], moved_shell(), vec![text("Waiting for the finish notice.")]].concat();
    let ended: Vec<String> = [waiting.clone(), vec![finished, text("The result.")]].concat();
    let handed: Vec<String> = [waiting.clone(), vec![handback("The result.")]].concat();
    let runs = [
        blocked_run(&[handback("The plan: three landings.")]),
        blocked_run(&[handback("The plan."), handback("The plan.\nBlocks hit: one-file-search (gate too strict): ok; x"), text("Delivered.")]),
        blocked_run(&[text("The plan.\n- **Blocks hit:** one-file-search, process failure.")]),
        blocked_run(&[text("   "), "not json".to_string()]),
        vec![result("x", "Exit code 1\nerror: pathspec")],
        vec![result("x", "PreToolUse:Write hook error: BLOCK TRIAGE only, check-id: store-write")],
        waiting,
        ended,
        handed,
        vec![through_the_module("BLOCKED: no tag (id: dispatch-guard)", Some("permission-rule"))],
        vec![through_the_module("String to replace not found in file.\nString: BLOCKED", None)],
    ];
    runs.iter().enumerate().map(|(i, rows)| dir.write(&format!("a{i}.jsonl"), &rows.join("\n"))).collect()
}

const REPORTS: [&str; 9] = [
    "Report.\n5. Blocks hit: none",
    "no blocks were hit",
    "x\r\n> blocks HIT : one-file-search gate too strict; store-write too strict",
    "x\rBlocks hit: none",
    "x\u{2028}**Blocks hit**: none",
    "\u{feff}Blocks hit: a TOO STRICT",
    "Blocks\nhit: none",
    "1)  _Blocks hit_\n: none",
    "see Blocks hit: none",
];

#[test]
fn the_cases_of_the_javascript_test_hold() {
    let dir = TempDir::new("blocks-hit");
    let files = transcripts(&dir);
    let env = Env::from_process();
    let kit_blocks = |file: &str| kit_blocks(file, &env);
    let waiting_turn = |file: &str| waiting_turn(file, &env);
    let blocks = kit_blocks(&files[0]);
    assert_eq!((blocks.len(), blocks[0].check.as_str()), (1, "one-file-search"));
    assert!(blocks[0].line.starts_with("BLOCKED: a line-range read"));
    assert_eq!(agent_report(&files[0]), "The plan: three landings.");
    assert_eq!(agent_reports(&files[1]).len(), 3);
    assert!(kit_blocks(&files[4]).is_empty() && kit_blocks(&files[10]).is_empty());
    assert_eq!(kit_blocks(&files[9]).iter().map(|block| block.check.as_str()).collect::<Vec<_>>(), ["dispatch-guard"]);
    assert!(waiting_turn(&files[6]) && !waiting_turn(&files[7]) && !waiting_turn(&files[8]) && !waiting_turn(&files[0]));
    assert!(names_blocks(REPORTS[0]) && !names_blocks(REPORTS[1]));
    assert!(kit_blocks("no-such-file").is_empty() && agent_report("no-such-file").is_empty() && !waiting_turn("no-such-file"));
}

#[test]
fn every_reader_answers_as_the_javascript_does() {
    let dir = TempDir::new("blocks-hit-parity");
    let files = transcripts(&dir);
    let env = Env::from_process();
    let checks = ["one-file-search", "store-write", "one-file-search", "a"].map(str::to_string);
    let ours: Vec<Value> = files
        .iter()
        .map(|f| {
            let blocks: Vec<Value> = kit_blocks(f, &env).into_iter().map(|b| json!({ "check": b.check, "line": b.line })).collect();
            json!([blocks, agent_report(f), agent_reports(f), waiting_turn(f, &env)])
        })
        .chain(REPORTS.iter().map(|r| json!([names_blocks(r), strict_checks(r, &checks), check_id_of(r, "unnamed")])))
        .collect();

    let input = dir.write("in.json", &json!({ "files": files, "reports": REPORTS, "checks": checks }).to_string());
    let module = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../hooks/legacy/lib/blocks-hit.mjs");
    let script = "import { readFileSync } from 'node:fs'; import { pathToFileURL } from 'node:url'; \
                  const m = await import(pathToFileURL(process.argv[1])); const i = JSON.parse(readFileSync(process.argv[2], 'utf8')); \
                  process.stdout.write(JSON.stringify([...i.files.map((f) => [m.kitBlocks(f), m.agentReport(f), m.agentReports(f), m.waitingTurn(f)]), \
                  ...i.reports.map((r) => [m.namesBlocks(r), m.strictChecks(r, i.checks), m.checkIdOf(r)]), [m.BLOCKS_HIT_RULE]]));";
    let out = std::process::Command::new("node").args(["--input-type=module", "-e", script, module, &input]).output().expect("node runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut theirs: Vec<Value> = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(theirs.pop(), Some(json!([BLOCKS_HIT_RULE])));
    assert_eq!(ours, theirs);
}
