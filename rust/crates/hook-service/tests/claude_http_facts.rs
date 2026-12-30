//! What the installed Claude Code does with hook lines of type `http`, against stand-ins only: no service of the kit runs. It
//! needs `claude` on the PATH: `cargo test -p hook-service --test claude_http_facts -- --ignored --nocapture`.

mod machine;
mod stand_in;

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use machine::Machine;
use serde_json::{json, Value};
use stand_in::{agent, hooks, model, plugin, session, shell, Answer, Post};

const EVENTS: [&str; 9] =
    ["PreToolUse", "PostToolUse", "PostToolUseFailure", "UserPromptSubmit", "PreCompact", "SubagentStart", "SubagentStop", "Stop", "SessionStart"];

fn free_port() -> (TcpListener, u16) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

fn line(port: u16, path: &str) -> Value {
    json!({ "type": "http", "url": format!("http://127.0.0.1:{port}/{path}"), "timeout": 3 })
}

/// Every event posts to a path of its name; `change` alters a line.
fn wiring(port: u16, change: impl Fn(&str, &mut Value)) -> Value {
    let hooks = EVENTS.map(|event| {
        let mut one = line(port, event);
        change(event, &mut one);
        (event.to_string(), json!([{ "hooks": [one] }]))
    });
    json!({ "hooks": serde_json::Map::from_iter(hooks) })
}

fn output(event: &str, fields: Value) -> Value {
    let mut fields = fields;
    fields["hookEventName"] = event.into();
    json!({ "hookSpecificOutput": fields })
}

fn counted(posts: &[Post]) -> BTreeMap<String, usize> {
    posts.iter().fold(BTreeMap::new(), |mut all, post| {
        *all.entry(post.path.clone()).or_default() += 1;
        all
    })
}

#[test]
#[ignore = "starts Claude Code"]
fn every_event_and_what_an_answer_does() {
    let machine = Machine::new();
    let (listener, port) = free_port();
    let posts = hooks(listener, |post| {
        let command = post.body["tool_input"]["command"].as_str().unwrap_or("");
        let text = |mark: &str, count: usize| format!("{mark}{}{mark}", "x".repeat(count));
        Answer::of(match (post.path.as_str(), command) {
            ("/PreToolUse", "echo refuse-me") => output("PreToolUse", json!({ "permissionDecision": "deny", "permissionDecisionReason": "REFUSED-BY-HTTP" })),
            ("/PreToolUse", "echo change-me") => output("PreToolUse", json!({ "updatedInput": { "command": "echo it-was-changed", "description": "trial" }, "additionalContext": "CONTEXT-BEFORE" })),
            ("/PostToolUse", _) => output("PostToolUse", json!({ "additionalContext": "CONTEXT-AFTER" })),
            ("/PostToolUseFailure", _) => output("PostToolUseFailure", json!({ "additionalContext": "CONTEXT-FAILED" })),
            ("/SubagentStart", _) => output("SubagentStart", json!({ "additionalContext": "CONTEXT-AGENT" })),
            ("/UserPromptSubmit", _) => output("UserPromptSubmit", json!({ "additionalContext": text("PART-ONE", 9_700) })),
            ("/second-part", _) => output("UserPromptSubmit", json!({ "additionalContext": text("PART-TWO", 9_700) })),
            ("/too-long", _) => output("UserPromptSubmit", json!({ "additionalContext": text("TOO-LONG", 28_000) })),
            ("/Stop", _) if post.body["stop_hook_active"] == false => json!({ "decision": "block", "reason": "STOP-HELD" }),
            ("/SubagentStop", _) if post.body["stop_hook_active"] == false => json!({ "decision": "block", "reason": "AGENT-HELD" }),
            _ => return Answer::of(""),
        })
    });
    let mut wired = wiring(port, |_, line| {
        line["headers"] = json!({ "x-from-env": "$TRIAL_VALUE|$TRIAL_UNLISTED" });
        line["allowedEnvVars"] = json!(["TRIAL_VALUE"]);
    });
    for more in ["second-part", "too-long"] {
        wired["hooks"]["UserPromptSubmit"][0]["hooks"].as_array_mut().unwrap().push(line(port, more));
    }
    let mut named = line(port, "by-name");
    named["url"] = "http://127.0.0.1:${TRIAL_PORT}/by-name".into();
    named["allowedEnvVars"] = json!(["TRIAL_PORT"]);
    wired["hooks"]["PostToolUse"][0]["hooks"].as_array_mut().unwrap().push(named);

    let calls = vec![shell("echo refuse-me"), shell("echo change-me"), agent(), shell("exit 3")];
    let (model, turns) = model(calls, vec![shell("echo in-agent")]);
    let env = [("TRIAL_VALUE", "a value"), ("TRIAL_UNLISTED", "hidden"), ("TRIAL_PORT", &port.to_string())];
    let printed = session(&machine, &plugin(&machine, &wired.to_string()), model, &["go", "/compact"], &env);

    let posts = posts.lock().unwrap();
    println!("posts: {:#?}", counted(&posts));
    let mut seen = std::collections::BTreeSet::new();
    for post in posts.iter().filter(|post| seen.insert(post.path.clone())) {
        println!("{} headers {:?}\n  body {}", post.path, post.headers, post.body);
    }
    for post in posts.iter().filter(|post| post.body["agent_id"].is_string()) {
        println!("of an agent: {} {} {}", post.path, post.body["agent_id"], post.body["agent_type"]);
    }
    let all = turns.lock().unwrap().iter().map(Value::to_string).collect::<String>();
    for mark in ["REFUSED-BY-HTTP", "it-was-changed", "CONTEXT-BEFORE", "CONTEXT-AFTER", "CONTEXT-FAILED", "CONTEXT-AGENT", "PART-ONE", "PART-TWO", "TOO-LONG", "STOP-HELD", "AGENT-HELD"] {
        println!("the model read {mark}: {}", all.matches(mark).count());
    }
    for line in printed.iter().filter(|line| line["subtype"] == "hook_response" && line["outcome"] != "success") {
        println!("hook_response {line}");
    }
    println!("last {}", printed.last().unwrap());
    let debug = fs::read_to_string(machine.dir.path("debug.txt")).unwrap_or_default();
    debug.lines().filter(|line| line.contains("SessionStart") || line.contains("by-name") || line.contains("http hook") || line.contains("HTTP hook")).take(40).for_each(|line| println!("debug {}", &line[..line.len().min(300)]));
}

/// One session whose hooks cannot answer; what became of each step.
fn failing(name: &str, port: u16, change: impl Fn(&str, &mut Value)) -> String {
    let machine = Machine::new();
    let (model, turns) = model(vec![shell("echo it-ran"), agent(), shell("exit 3")], vec![shell("echo agent-ran")]);
    let printed = session(&machine, &plugin(&machine, &wiring(port, change).to_string()), model, &["go", "/compact"], &[]);
    let turns = turns.lock().unwrap();
    let results: Vec<String> = turns.last().and_then(|last| last.as_array().cloned()).unwrap_or_default().iter().flat_map(|message| message["content"].as_array().cloned().unwrap_or_default())
        .filter(|block| block["type"] == "tool_result").map(|block| block["content"].to_string().chars().take(220).collect()).collect();
    let mut told: Vec<String> = printed.iter().filter(|line| line["subtype"] == "hook_response").map(|line| format!("{}:{}", line["hook_event"].as_str().unwrap_or(""), line["outcome"].as_str().unwrap_or(""))).collect();
    told.dedup();
    let sample = printed.iter().find(|line| line["subtype"] == "hook_response" && line["outcome"] != "success").map(ToString::to_string).unwrap_or_default();
    let ends: Vec<String> = printed.iter().filter(|line| line["type"] == "result").map(|line| format!("{} {}", line["subtype"], line["result"])).collect();
    let took = printed.iter().filter(|line| line["type"] == "result").map(|line| line["duration_ms"].to_string()).collect::<Vec<_>>();
    format!("=== {name}\n  turns {}, results {results:#?}\n  hooks {told:?}\n  sample {}\n  ends {ends:?} after {took:?} ms", turns.len(), sample.chars().take(500).collect::<String>())
}

#[test]
#[ignore = "starts Claude Code"]
fn an_answer_that_does_not_come() {
    let closed = free_port().1;
    let serve = |status: u16, text: &'static str, after: u64| {
        let (listener, port) = free_port();
        hooks(listener, move |_| Answer { status, text: text.to_string(), after: Duration::from_secs(after) });
        port
    };
    let block = |on: &'static str| move |event: &str, line: &mut Value| if event == on { line["onFailure"] = "block".into() };
    let leave = |_: &str, _: &mut Value| {};
    let told = thread::scope(|scope| {
        let runs = [
            scope.spawn(|| failing("closed port, call blocks", closed, block("PreToolUse"))),
            scope.spawn(|| failing("closed port, nothing set", closed, leave)),
            scope.spawn(|| failing("status 500, call blocks", serve(500, "{}", 0), block("PreToolUse"))),
            scope.spawn(|| failing("plain text, call blocks", serve(200, "no json", 0), block("PreToolUse"))),
            scope.spawn(|| failing("past the timeout, call blocks", serve(200, "", 6), block("PreToolUse"))),
            scope.spawn(|| failing("closed port, prompt blocks", closed, block("UserPromptSubmit"))),
            scope.spawn(|| failing("closed port, end blocks", closed, block("Stop"))),
        ];
        runs.map(|run| run.join().unwrap_or_else(|_| "=== it did not end".to_string()))
    });
    println!("{}", told.join("\n"));
}
