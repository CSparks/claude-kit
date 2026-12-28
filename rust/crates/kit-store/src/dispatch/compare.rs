//! Agreement with the JavaScript on the same inputs, measured in one node process (compare.mjs).

use std::collections::HashSet;
use std::io::Write;
use std::process::{Command, Stdio};

use kit_base::{jstext, Env};
use serde_json::{json, Value};

use super::context_breakdown::{context_breakdown, waste_of, Breakdown};
use super::inbox_rulings::{is_ruling, Ruling};
use super::{agent_context, code_index_extract, dispatch_broker, dispatch_context, dispatch_job, dispatch_outcomes, gate_jobs, harness_frames};
use super::{limits, ruling_messages, superseded_decisions, turn_text};
use crate::tickets::model_tag::Definitions;
use crate::{agent_claims, agent_gate_guide};

#[derive(Default)]
pub(super) struct Cases {
    asked: Vec<Value>,
    answered: Vec<Value>,
}

impl Cases {
    pub(super) fn add(&mut self, function: &str, args: Value, answer: impl Into<Value>) {
        self.asked.push(json!({ "fn": function, "args": args }));
        self.answered.push(answer.into());
    }

    pub(super) fn check(self, state: &str) {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/dispatch/compare.mjs");
        let mut node = Command::new("node")
            .arg(script)
            .env("CLAUDE_KIT_TURN_STATE", state)
            .env("CLAUDE_KIT_HOLDERS_DIR", format!("{state}/holders"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("node starts");
        node.stdin.take().expect("piped").write_all(jstext::to_json(&Value::Array(self.asked.clone())).as_bytes()).expect("list sent");
        let output = node.wait_with_output().expect("node ends");
        assert!(output.status.success(), "node failed");
        let expected: Vec<Value> = serde_json::from_slice(&output.stdout).expect("a JSON list");
        assert_eq!(expected.len(), self.answered.len());
        for ((case, js), rust) in self.asked.iter().zip(&expected).zip(&self.answered) {
            assert_eq!(jstext::to_json(rust), jstext::to_json(js), "differs on {case}");
        }
        println!("compared {} cases", expected.len());
    }
}

fn breakdown_value(found: Option<Breakdown>) -> Value {
    found.map_or(Value::Null, |b| b.to_value())
}

fn transcript(dir: &std::path::Path) -> String {
    let rows = [
        json!({ "type": "user", "message": { "content": "brief \u{1f600} text" } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "1", "name": "Bash", "input": { "command": "cargo test" } }, { "type": "text", "text": "running" }] } }),
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "1", "content": "word ".repeat(3000) }] } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "2", "name": "Read", "input": { "file_path": "/a/very/long/path/that/goes/on/and/on/until/it/is/clipped.rs" } }] } }),
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "2", "content": [{ "type": "text", "text": "x" }, { "type": "image" }, { "other": 1 }] }] } }),
        json!({ "type": "user", "message": { "content": "do it" } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": " above " }, { "type": "tool_use", "id": "3", "name": "Agent", "input": { "a": 1 } }] } }),
    ];
    let path = dir.join("transcript.jsonl");
    let body: Vec<String> = rows.iter().map(jstext::to_json).collect();
    std::fs::write(&path, body.join("\n")).expect("fixture file");
    path.to_string_lossy().into_owned()
}

#[test]
fn the_pure_answers_match_the_javascript() {
    let dir = std::env::temp_dir().join(format!("kit-dispatch-compare-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("fixture folder");
    let state = dir.to_string_lossy().into_owned();
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &state);
    let kit_root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let kit_root = kit_base::jspath::normalize(kit_base::jspath::Style::native(), kit_root);
    let definitions = Definitions { env: &env, kit_root: &kit_root };
    let mut cases = Cases::default();

    for model in ["claude-opus-5-1", "Haiku", "qwen", "xsonnet", "sonnet2", "", "  ", "local-qwen-32b"] {
        cases.add("familyOf", json!([model]), dispatch_outcomes::family_of(model));
    }
    for path in ["a.rs", "A.MD", "x/Cargo.lock", "yarn.lock", "a/b", ".gitignore", "a.tar.gz", "q.YML"] {
        let class = code_index_extract::classify(path).map(|c| json!({ "kind": c.kind, "lang": c.lang }));
        cases.add("classify", json!([path]), class.unwrap_or(Value::Null));
    }
    for (before, after) in [(0, 300), (0, 601), (601, 604), (601, 605), (0, 301)] {
        cases.add("fileLengthVerdict", json!([before, after]), limits::file_length_verdict(before, after));
    }
    let frames = [
        "<system-reminder>a</system-reminder>\nhello",
        "hi <agent-message> there",
        "x\n  <channel source=\"y\">z</CHANNEL> tail",
        "[subagent hand-back] q",
        "\u{feff} Stop hook feedback: x",
        "<local-command-stdout>\nunclosed",
        "plain",
    ];
    for text in frames {
        cases.add("harnessFrame", json!([text]), harness_frames::harness_frame(text));
        cases.add("ownWords", json!([text]), harness_frames::own_words(text));
    }
    for value in ["KIT-D001, KIT-D002", "KIT-D001 KIT-D002 (3, 4) and KIT-D003", "KIT-D004 (the row) & KIT-D005/KIT-D006", "none", "[KIT-D001]"] {
        cases.add("wholeSupersededIds", json!([value]), superseded_decisions::whole_superseded_ids(value));
    }
    let decisions = vec![
        "---\ntitle: A (supersedes KIT-D010 and KIT-D011 clause 2)\nsummary: \"supersedes GG-D095 (2)\"\n---\n".to_string(),
        "\u{feff}---\r\nsupersedes: RDG-D071 # old\r\namends: KIT-D061#4, KIT-D062 (clause 7)\r\n---\r\n".to_string(),
    ];
    let mut superseded: Vec<String> = superseded_decisions::superseded_ids(&decisions).into_iter().collect();
    superseded.sort();
    cases.add("supersededIds", json!([decisions]), superseded);
    cases.add("replacedClauses", json!([decisions]), json!(superseded_decisions::replaced_clauses(&decisions)));
    let notes = [
        "Chris said: no",
        "a standing order",
        "(bug) Chris said the gate is wrong",
        "(feature) **maintainer:** x",
        "moved verbatim",
        "VERBATIM 'do not do that ever again'",
        "he wrote \u{201c}one two three four five\u{201d}",
        "the chris-marker 2026-01-02",
        "it's the dog's bone, isn't it's",
        "Chrissy said no",
        "\u{1f600}\u{1f600} maintainer \u{e9} wants it",
    ];
    for note in notes {
        cases.add("isRuling", json!([note, "Chris"]), is_ruling(note, "Chris"));
    }
    for brief in ["KIT-T1 AB-T12345 x-KIT-T2, RDG-T3 KIT-T1", ""] {
        cases.add("ticketsCited", json!([brief]), dispatch_context::tickets_cited(brief));
    }
    let handoffs = ["## Handoff abcdef123456\njobs: 1\n**State**: x\nNext : y; Files: z", "**Handoff**\nJobs: a\n\nHandoff 0123456789\nState: b", "Handoffs\n"];
    for text in handoffs {
        cases.add("hasHandoff", json!([text, "abcdef123456"]), agent_context::has_handoff(text, "abcdef123456"));
        cases.add("handoffCount", json!([text, "abcdef123456"]), agent_context::handoff_count(text, "abcdef123456"));
    }
    for command in ["sed -n 20,70p f", "sed -n '12p' f", "awk 'NR>=10 && NR<=20' f", "head -n 40 f", "tail -30 f", "cat f", "ahead -3"] {
        cases.add("readRange", json!([command, "f"]), agent_gate_guide::read_range(command, "f").map_or(Value::Null, Value::from));
        cases.add("linesRange", json!([command]), agent_gate_guide::lines_range(command));
    }
    cases.add("gateGuide", json!([]), agent_gate_guide::gate_guide());
    for (prompt, tree) in [("[paths: a, /t/b\tc]", "/t/"), ("[Paths: C:\\t\\x]", "C:\\t"), ("[paths:  ]", "/t")] {
        cases.add("declaredPaths", json!([prompt, tree]), json!(dispatch_broker::declared_paths(prompt, tree)));
    }
    let owned = dispatch_broker::OwnedTree { agent: "a", tree: "/t", pid: 3, lane: "rg", home: "/h", footer: "f" };
    cases.add("brokerOwnedMessage", json!([{ "agent": "a", "tree": "/t", "held": { "pid": 3 }, "lane": "rg", "home": "/h", "footer": "f" }]), dispatch_broker::broker_owned_message(&owned));
    let claimant = json!({ "session": "s", "agent": "a", "label": "l" }).as_object().cloned().expect("object");
    cases.add(
        "claimMessage",
        json!([{ "rel": "r", "tree": "t", "claimants": [claimant], "footer": "f", "mainThread": true }]),
        agent_claims::claim_message("r", "t", std::slice::from_ref(&claimant), "f", true),
    );
    cases.add("rulingDemand", json!(["2026-x"]), ruling_messages::ruling_demand("2026-x"));
    let ruling = Ruling { id: "i".into(), file: "i.md".into(), days: None, age: "1d".into(), title: "t".repeat(120), captured_ms: 0.0, written_ms: 0.0 };
    cases.add("planBlock", json!([[{ "id": "i", "age": "1d", "title": "t".repeat(120) }], { "pending": 3 }]), ruling_messages::plan_block(&[ruling], "", 3));

    let file = transcript(&dir);
    cases.add("contextBreakdown", json!([file]), breakdown_value(context_breakdown(&file, &env, &keep)));
    // The Rust writes the cache; the JavaScript reads it back.
    cases.add("wasteOf", json!([file]), breakdown_value(waste_of(&file, &env, &keep)));
    for (id, adjacent) in [(None, false), (Some("3"), true), (Some("2"), false)] {
        let turn = turn_text::turn_text(&file, id, adjacent).map(|t| {
            let blocks: Vec<Value> = t.blocks.iter().map(|b| json!({ "kind": b.kind, "text": b.text, "afterStop": b.after_stop })).collect();
            json!({ "lastUser": t.last_user, "prose": t.prose, "newestProse": t.newest_prose, "blocks": blocks })
        });
        let options = id.map_or_else(|| json!({}), |id| json!({ "beforeToolUseId": id, "adjacent": adjacent }));
        cases.add("turnText", json!([file, options]), turn.unwrap_or(Value::Null));
    }
    let calls: Vec<Value> = turn_text::turn_calls(&file, &HashSet::from(["Agent"]))
        .expect("readable")
        .into_iter()
        .map(|c| json!({ "id": c.id, "name": c.name, "input": c.input, "denied": c.denied }))
        .collect();
    cases.add("turnCalls", json!([file, ["Agent"]]), calls);

    cases.add("jobsSection", json!([kit_root]), gate_jobs::jobs_section(&definitions, Some(&kit_root)).expect("table"));
    let inputs = [json!({}), json!({ "prompt": "[job: nope]" }), json!({ "prompt": "[job: fix]", "model": "haiku", "subagent_type": "x" }), json!({ "prompt": "[job: fix]" })];
    for input in inputs {
        let prompt = input.get("prompt").and_then(Value::as_str).unwrap_or("").to_string();
        let query = dispatch_job::JobQuery { definitions: &definitions, root: &kit_root, input: &input, prompt: &prompt, footer: "f" };
        let block = dispatch_job::job_block(&query).expect("table");
        cases.add("jobBlock", json!([{ "root": kit_root, "input": input, "prompt": prompt, "footer": "f" }]), json!(block));
    }

    for (script, limit) in [("flush.mjs", ""), ("holder-beat.mjs", ""), ("holder-beat.mjs", "250"),("x.mjs", ""), ("x.mjs", "250"), ("x.mjs", "0x10"), ("flush.mjs", "abc"), ("x.mjs", "-1")] {
        let mut with = Env::empty(false);
        with.set(crate::hook_limits::LIMIT_ENV, limit);
        cases.add("hookLimitMs", json!([script, { "CLAUDE_KIT_HOOK_LIMIT_MS": limit }]), crate::hook_limits::hook_limit_ms(script, &with) as u64);
    }

    cases.check(&state);
    let _ = std::fs::remove_dir_all(dir);
}

/// Collapsing nothing: the fixtures hold no repeated lines.
fn keep(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| l.to_string()).collect()
}
