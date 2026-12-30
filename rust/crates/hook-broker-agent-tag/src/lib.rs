//! PreToolUse (Bash|PowerShell): tags a subagent's broker calls with `--agent <id>` and gives every wait a timeout
//! inside the harness's foreground window (hooks/broker-agent-tag.mjs, KIT-D115). Changes the input only.

use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};
use hook_core::{Answer, Call, Check, Verdict};
use kit_broker::broker_calls::broker_calls;
use kit_broker::js_value;
use kit_broker::slots::wait_limits::{HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S, TOOL_MARGIN_S};
use serde_json::{Number, Value};

pub const CHECK: &dyn Check = &BrokerAgentTag;

const MS_PER_S: f64 = 1000.0;

static CALL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"((?<![A-Za-z0-9_])node(?:\.exe)?\s+(?:--\S+\s+)*["']?(?:[^\s"';&|]*[\\/])?(submit|wait|watch)\.mjs["']?)(?=\s|$)"#)
});
static AGENT_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"--agent(?![A-Za-z0-9_])"));
static TIMEOUT_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"--timeout(?![A-Za-z0-9_])"));
static TOOL_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"--tool-timeout(?![A-Za-z0-9_])"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

pub struct BrokerAgentTag;

/// A number as JavaScript writes it in JSON: a whole one has no point.
fn js_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < i64::MAX as f64 {
        return Value::from(value as i64);
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

impl Check for BrokerAgentTag {
    fn name(&self) -> &'static str {
        "broker-agent-tag"
    }

    fn check_id(&self) -> &'static str {
        "agent-tag"
    }

    fn run(&self, call: &Call) -> Verdict {
        let agent = call.agent();
        let command = call.payload.written_command();
        if agent.is_empty() || !command.contains(".mjs") {
            return Ok(Answer::pass());
        }
        let calls = broker_calls(command);
        if !calls.iter().any(|c| matches!(c.script.as_str(), "submit" | "wait" | "watch")) {
            return Ok(Answer::pass());
        }
        let default = MAX_FOREGROUND_WAIT_S as f64;
        let named = calls.iter().find(|c| c.script == "wait").map(|c| &c.words);
        let given = named.and_then(|words| {
            let at = words.iter().position(|w| w == "--timeout")?;
            words.get(at + 1).map(|w| js_value::text_number(w))
        });
        let wait_s = given.filter(|n| !n.is_nan() && *n != 0.0).unwrap_or(default);
        let waits = named.is_some();
        let tool_ms = f64::min((wait_s + TOOL_MARGIN_S as f64) * MS_PER_S, HARNESS_FOREGROUND_S as f64 * MS_PER_S);
        let has = |flag: &Regex| flag.is_match(command).unwrap_or(false);
        let tagged = CALL.replace_all(command, |found: &Captures| {
            let mut text = found[1].to_string();
            let waiting = &found[2] == "wait";
            if !has(&AGENT_FLAG) {
                text.push_str(&format!(" --agent {agent}"));
            }
            if waiting && !has(&TIMEOUT_FLAG) {
                text.push_str(&format!(" --timeout {default}"));
            }
            if waiting && !has(&TOOL_FLAG) {
                text.push_str(&format!(" --tool-timeout {}", tool_ms / MS_PER_S));
            }
            text
        });
        if tagged == command && !waits {
            return Ok(Answer::pass());
        }
        let mut input = call.payload.written_input().clone();
        input.insert("command".to_string(), Value::from(tagged.into_owned()));
        if waits {
            input.insert("timeout".to_string(), js_number(tool_ms));
        }
        Ok(Answer::pass().change_input(input))
    }
}
