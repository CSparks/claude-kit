//! The shell calls of `hooks/legacy/shell-checks-parity*.test.mjs` as cases for one Rust check. The calls, the repo they run
//! in and the events a hook is wired to are all read from the JavaScript files.

use hook_core::Check;
use serde_json::{json, Value};

use crate::compare::{compare_listed, Pair, Report};
use crate::node::node;
use crate::side::Side;

const CASES: &str = r#"
  const calls = ['shell-checks-parity.test.mjs', 'shell-checks-parity-refused.test.mjs'].flatMap((file) => {
    const found = /compareCalls\((\{[\s\S]*?\}),\s*ok\)/.exec(readFileSync(`hooks/legacy/${file}`, 'utf8'));
    return Object.entries(new Function(`return (${found[1]})`)()).map(([name, call]) => ({ name, ...call }));
  });
  print(calls);
"#;

const SEED: &str = r#"
  const { cpSync, mkdirSync, writeFileSync } = await import('node:fs');
  const { join } = await import('node:path');
  const { project, git, cleanup } = await import('./hooks/test-harness.mjs');
  const found = /^function seedRepo\(\) \{\r?\n([\s\S]*?)^\}/m.exec(readFileSync('hooks/legacy/shell-checks-harness.mjs', 'utf8'));
  const seed = new Function('project', 'mkdirSync', 'writeFileSync', 'join', 'git', found[1])(project, mkdirSync, writeFileSync, join, git);
  for (const to of input) cpSync(seed, to, { recursive: true, force: true });
  cleanup();
  print(true);
"#;

const WIRED: &str = r#"
  const { SHELL_CHECKS } = await import('./hooks/lib/shared-run/shell-checks-list.mjs');
  print(Object.keys(SHELL_CHECKS).filter((event) => SHELL_CHECKS[event].includes(input)));
"#;

const BEFORE: &str = "PreToolUse";
const AFTER: &str = "PostToolUse";
const FAILED: &str = "PostToolUseFailure";

/// One call of the JavaScript's own parity tests.
#[derive(Clone, Debug)]
pub struct ShellCase {
    pub name: String,
    pub command: String,
    pub tool: String,
    pub background: bool,
    pub agent: bool,
    /// The hook, as `<name>.mjs`, that refuses the call.
    pub refused_by: Option<String>,
}

impl ShellCase {
    /// The payload of this call for one event, `number` counting calls from 1.
    pub fn payload(&self, number: usize, event: &str, side: &Side) -> Value {
        let mut payload = json!({
            "session_id": "parity", "tool_use_id": format!("call-{number}"), "tool_name": self.tool,
            "transcript_path": "", "cwd": side.repo, "hook_event_name": event,
            "tool_input": { "command": self.command, "description": "a call" },
        });
        if self.background {
            payload["tool_input"]["run_in_background"] = json!(true);
        }
        if self.agent {
            payload["agent_id"] = json!("agentparity");
            payload["agent_type"] = json!("implementer");
        }
        match event {
            AFTER => payload["tool_response"] = json!({ "stdout": "done", "stderr": "" }),
            FAILED => payload["error"] = json!("exit 1"),
            _ => {}
        }
        payload
    }
}

/// The passing calls, then the refused ones.
pub fn ready_cases() -> Vec<ShellCase> {
    let calls = node(CASES, &Value::Null);
    let calls = calls.as_array().expect("a list of calls");
    calls
        .iter()
        .map(|call| ShellCase {
            name: call["name"].as_str().expect("name").to_string(),
            command: call["command"].as_str().expect("command").to_string(),
            tool: call["tool"].as_str().unwrap_or("Bash").to_string(),
            background: call["background"].as_bool().unwrap_or(false),
            agent: call["agent"].as_bool().unwrap_or(false),
            refused_by: call["refusedBy"].as_str().map(str::to_string),
        })
        .collect()
}

/// Gives each fixture the repo the JavaScript's parity tests run in.
pub fn seed_repos(sides: &[Side]) {
    let repos: Vec<&String> = sides.iter().map(|side| &side.repo).collect();
    node(SEED, &json!(repos));
}

/// The pair the calls run in, one after another, so state a call leaves is there for the next.
pub fn seeded_pair() -> Pair {
    let pair = Pair::new(|_| {});
    seed_repos(&pair.sides);
    pair
}

/// Runs every call at every event `hooks/<check>.mjs` is wired to; each report is named `<event>: <call>`. A refused
/// call has no after-events; a passing one writes a file first, as the call would.
pub fn shell_reports(check: &dyn Check) -> Vec<(String, ShellCase, Report)> {
    let wired: Vec<String> = serde_json::from_value(node(WIRED, &json!(format!("{}.mjs", check.name())))).expect("events");
    assert!(!wired.is_empty(), "{} is not a shell check", check.name());
    let pair = seeded_pair();
    let mut reports = Vec::new();
    for (i, case) in ready_cases().iter().enumerate() {
        let number = i + 1;
        let mut run = |event: &str| {
            if wired.iter().any(|w| w == event) {
                let report = pair.compare(check, |side| case.payload(number, event, side));
                reports.push((format!("{event}: {}", case.name), case.clone(), report));
            }
        };
        run(BEFORE);
        if case.refused_by.is_some() {
            continue;
        }
        for side in &pair.sides {
            side.write(&format!("repo/made-{number}.ts"), "export const made = 1;\n");
        }
        run(AFTER);
        run(FAILED);
    }
    reports
}

/// The one test a shell hook's port needs: every ready case and every listed difference of the hook. Panics with each
/// failing case, and when the JavaScript does not refuse a call the fixture should make it refuse.
pub fn check_shell_hook(check: &dyn Check) {
    let script = format!("{}.mjs", check.name());
    let mut failed = Vec::new();
    for (name, case, report) in shell_reports(check) {
        if case.refused_by.as_ref() == Some(&script) && report.javascript.status != 2 {
            failed.push(format!("{name}: the JavaScript did not refuse it, so the fixture is wrong"));
        }
        if let Err(why) = &report.verdict {
            failed.push(format!("{name}: {why}"));
        }
    }
    let listed = compare_listed(check, |side| seed_repos(std::slice::from_ref(side)));
    failed.extend(listed.iter().filter_map(|report| report.verdict.clone().err()));
    assert!(failed.is_empty(), "{} failing case(s):\n{}", failed.len(), failed.join("\n"));
}
