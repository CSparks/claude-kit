//! PreToolUse (Bash|PowerShell): a subagent may make one bounded wait on the broker; everything else that parks its
//! context is refused (hooks/broker-wait-gate.mjs, KIT-D115). The main thread is never gated. [`RELEASE`] is the port of
//! broker-wait-release.mjs, which shares the state.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jstext;
use kit_broker::broker_calls::{broker_calls, uses_cargo, uses_tool, BrokerCall};
use kit_broker::js_value;
use kit_broker::slots::broker_dir::broker_dir;
use kit_broker::slots::broker_wait_state::{digest, job_id, wait_slot};
use kit_broker::slots::wait_limits::{HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S};
use kit_shell::command_leads::{without_data_segment_arguments, without_inline_code};
use kit_shell::continued_lines::joined_in_doubt;
use kit_store::exclusions::{exclude_footer, marker_excluded_lines};
use regex::Regex;
use serde_json::{json, Value};

mod long_waits;
mod release;

pub use long_waits::long_waits;
pub use release::{BrokerWaitRelease, RELEASE};

pub const CHECK: &dyn Check = &BrokerWaitGate;

const CHECK_ID: &str = "broker-wait";
const MAX_TOOL_TIMEOUT_MS: f64 = 300_000.0;
const MAX_WAIT_S: f64 = 300.0;
const SPLIT: &str = "\\\n";
const AT_COMMAND: &str = r"(?:^|[;&|(\n]|(?-u:\b)do|(?-u:\b)then)\s*";

static BROKER_STATE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)target[\\/]broker"));
static BUILD_TOOL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:cmake|ctest|msbuild|ninja|make|mingw32-make|nmake|devenv|xcodebuild|gradlew?|mvn|ant)(?:\.exe|\.bat|\.cmd)?$")
});
static WAITING: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?i){AT_COMMAND}(?:sleep|start-sleep)(?-u:\b)|(?-u:\b)tail\s+-\w*[fF]|(?-u:\b)get-content(?-u:\b)[^|;&]*-wait(?-u:\b)"))
});
/// A `while` or `until` in command position; the second group marks a `read` loop, which drains a pipe and waits on nothing.
static POLL_LOOP: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?i){AT_COMMAND}(?:while|until)(?-u:\b)(\s+(?:IFS=\S*\s+)?read(?-u:\b))?")));
static COUNT_LOOP: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?i){AT_COMMAND}(?:for|foreach)(?-u:\b)")));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

pub struct BrokerWaitGate;

pub(crate) fn list_of(state: &Value, key: &str) -> Vec<String> {
    state[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

pub(crate) fn words_of(call: &BrokerCall) -> Vec<&str> {
    call.words.iter().map(String::as_str).collect()
}

fn flag_value<'a>(words: &[&'a str], name: &str) -> Option<&'a str> {
    let at = words.iter().position(|w| *w == name)?;
    words.get(at + 1).copied()
}

fn polls_in_loop(shell: &str) -> bool {
    POLL_LOOP.captures_iter(shell).any(|c| c.get(1).is_none())
}

/// What is kept of a command that passes: the jobs it waits on and its own digest where it submits one.
fn kept_calls(command: &str, calls: &[BrokerCall]) -> [(&'static str, Vec<String>); 2] {
    let waits = calls.iter().filter(|c| c.script == "wait").map(|c| job_id(&words_of(c)).to_string()).filter(|job| !job.is_empty());
    let submits = calls.iter().filter(|c| c.script == "submit").map(|_| digest(command));
    [("waited", waits.collect()), ("submits", submits.collect())]
}

fn add_kept(state: &mut Value, added: [(&'static str, Vec<String>); 2]) {
    for (key, added) in added {
        let mut list = list_of(state, key);
        list.extend(added);
        state[key] = list.into();
    }
}

/// Takes out of `state` what an earlier reading of this same call kept: `written`, the command as it was sent, passed, so
/// none of it stood there before.
fn forget_own(state: &mut Value, written: &str) {
    for (key, own) in kept_calls(written, &broker_calls(written)) {
        let list: Vec<String> = list_of(state, key).into_iter().filter(|held| !own.contains(held)).collect();
        state[key] = list.into();
    }
}

/// What is wrong with a call. `state` gives what this agent already waited on and submitted, asked only when needed.
fn problems(command: &str, input: &serde_json::Map<String, Value>, calls: &[BrokerCall], state: &dyn Fn() -> Value) -> Vec<String> {
    let mut found = Vec::new();
    let background = input.get("run_in_background").is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"));
    if background && (!calls.is_empty() || uses_cargo(command)) {
        found.push("a broker or cargo command in the background: the agent stays alive on it".to_string());
    } else if background && uses_tool(command, &BUILD_TOOL) {
        found.push("a build or test tool in the background: a subagent cannot wait on it and its shells end with it".to_string());
    }
    let timeout = input.get("timeout");
    if js_value::number(timeout) > MAX_TOOL_TIMEOUT_MS {
        found.push(format!("a Bash timeout of {} ms: no call may run past 5 minutes", timeout.map_or_else(String::new, js_value::string)));
    }
    for broker in calls {
        let words = words_of(broker);
        let script = broker.script.as_str();
        if script == "watch" || (script == "broker" && matches!(broker.sub.as_str(), "watch" | "wait")) {
            let name = if script == "broker" { format!("broker.mjs {}", broker.sub) } else { "watch.mjs".to_string() };
            found.push(format!("{name}: following the checkout is the orchestrator's job"));
        }
        if words.contains(&"--wait") {
            found.push(format!("{script}.mjs --wait: a submit never waits"));
        }
        if script == "wait" {
            if flag_value(&words, "--timeout").map_or(f64::NAN, js_value::text_number) > MAX_WAIT_S {
                found.push(format!("wait.mjs --timeout over {MAX_WAIT_S} s"));
            }
            let job = job_id(&words);
            if !job.is_empty() && list_of(&state(), "waited").iter().any(|held| held == job) {
                found.push(format!("a second wait on {job}: that is polling"));
            }
        }
        if script == "submit" && !words.contains(&"--revises") && list_of(&state(), "submits").contains(&digest(command)) {
            found.push("the same submit repeated verbatim: re-running a job to read its status".to_string());
        }
    }
    let text = without_data_segment_arguments(command);
    let on_broker = !calls.is_empty() || BROKER_STATE.is_match(&text);
    let mut shell = without_inline_code(&text);
    if shell.contains(SPLIT) {
        // A word split inside the quotes of a shell's `-c` text is whole to that shell.
        shell = format!("{shell}\n{}", joined_in_doubt(&shell, '\\'));
    }
    let polls = (WAITING.is_match(&shell) || polls_in_loop(&shell)) && on_broker;
    if polls || (COUNT_LOOP.is_match(&shell) && !calls.is_empty()) {
        found.push("a sleep, poll or tail loop around the broker".to_string());
    }
    found.extend(long_waits(&shell));
    found
}

fn message(call: &Call, found: &[String]) -> String {
    let dir = broker_dir(&call.kit_root);
    let (wait, harness) = (MAX_FOREGROUND_WAIT_S, HARNESS_FOREGROUND_S);
    let listed: Vec<String> = found.iter().map(|f| format!("  - {f}")).collect();
    format!(
        "
BLOCKED: waiting on the broker the wrong way (KIT-D115).
{}

What to do instead, by what you are waiting on (one call each, then end your turn if it is not done):
  • a long command (a probe capture, census or test run over about {wait} s): ONE `builds --run \"<command>\" --out <file> --timeout {wait} --tool-timeout {harness}`
    call, nothing chained after it. It waits once itself. If it says still running, end your turn: write the handoff naming
    the run id, its output file and `builds --result <id>` (KIT-T1283). wait.mjs waits on broker jobs only; a tail -F, a sleep
    or a second wait after it is refused. A haiku run-monitor ([job: run-monitor], KIT-D171) or the orchestrator collects it
    and resumes you with the filtered numbers, from the run's line in target/broker/finished.log
    (its one Monitor: `tail -n 0 -F target/broker/finished.log | grep --line-buffered -E \"<run ids>\"`), and you read it once.
  • a broker job you submitted: wait ONCE with `node \"{dir}/wait.mjs\" <job id> --root <tree> --timeout {wait}` in the foreground;
    if it still runs, write the handoff (job ids, state, next steps, file pointers in the ticket Notes) and end with nothing
    running; the orchestrator resumes you from the job's finished.log line.
  • an edit of a file a build compiles: send the edit; it waits by itself and lands when the build lets the file go (KIT-D240).
No polling, no loops, no background waits, no re-running a job to read it, never `sleep`.
The harness moves any foreground call to the background at {harness} s whatever its timeout (at most 300000 ms is
the ceiling, KIT-D104), so a build or test that cannot finish in one foreground call of about that length is scoped
down (a narrower target, one test by name); if it still cannot fit, write a Handoff block in the ticket Notes naming
the exact command and end: the orchestrator runs it in the background and resumes you.
A call the harness already moved to the background (\"moved to the background\" notice): Read its output file at most
once, never sleep, poll or wait on it, write the Handoff block and end.
",
        listed.join("\n")
    )
}

impl Check for BrokerWaitGate {
    fn name(&self) -> &'static str {
        "broker-wait-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let agent = call.agent();
        if agent.is_empty() {
            return Ok(Answer::pass());
        }
        let command = jstext::trim(call.payload.command());
        if command.is_empty() || !call.adopted() || call.excluded(CHECK_ID, &call.root()) {
            return Ok(Answer::pass());
        }
        let marks = marker_excluded_lines(command, CHECK_ID);
        if marks.whole_file || !marks.lines.is_empty() {
            return Ok(Answer::pass());
        }
        let (root, slot) = (call.root(), wait_slot(&agent));
        let held = std::cell::OnceCell::new();
        let state = || {
            held.get_or_init(|| {
                let mut state = json!({ "waited": [], "submits": [] });
                if let Some(Value::Object(read)) = tree_changes::turns_of(call).read(&root, &slot) {
                    read.into_iter().for_each(|(key, value)| state[key] = value);
                }
                if call.payload.is_second_reading() {
                    forget_own(&mut state, jstext::trim(call.payload.written_command()));
                }
                state
            })
            .clone()
        };
        let calls = broker_calls(command);
        let found = problems(command, call.payload.tool_input(), &calls, &state);
        if !found.is_empty() {
            return Ok(Answer::refuse(message(call, &found) + &exclude_footer(CHECK_ID, &call.transcript())));
        }
        let kept_of = kept_calls(command, &calls);
        if kept_of.iter().any(|(_, added)| !added.is_empty()) {
            let mut kept = state();
            if call.payload.is_second_reading() {
                let written = jstext::trim(call.payload.written_command());
                add_kept(&mut kept, kept_calls(written, &broker_calls(written)));
            }
            add_kept(&mut kept, kept_of);
            tree_changes::turns_of(call).write(&root, &kept, &slot);
        }
        Ok(Answer::pass())
    }
}
