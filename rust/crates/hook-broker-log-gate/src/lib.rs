//! PreToolUse (Bash|PowerShell|Monitor): an agent that follows or searches the broker's daemon log leaves the pipeline
//! running after its shell dies (hooks/broker-log-gate.mjs, KIT-T697). A one-shot read of one named job log passes.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jstext;
use kit_broker::slots::broker_dir::broker_dir;
use kit_shell::shell_segments::{segments, AMBIGUOUS_MESSAGE};
use kit_store::exclusions::{exclude_footer, marker_excluded_lines};
use regex::Regex;

pub const CHECK: &dyn Check = &BrokerLogGate;

const CHECK_ID: &str = "broker-log";

static LOGS_PATH: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?i)broker[\\/](?:lanes[\\/][^\\/\s"']+[\\/])?logs(?:[\\/]|$)|(?-u:\b)lanes[\\/][^\\/\s"']+[\\/]logs(?:[\\/]|$)"#)
});
const READ_TOOLS: &str = "grep|egrep|fgrep|rg|ag|ack|sed|awk|findstr|select-string|sls|cat|head|tail|type|get-content|gc|less|more";
static READ_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^(?:{READ_TOOLS})$")));
static READ_TOOL_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?i)(?-u:\b)(?:{READ_TOOLS})(?-u:\b)")));
static TAIL_FOLLOW: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-[A-Za-z]*[fF][A-Za-z]*|--follow(?:=\S+)?)$"));
static DAEMON_LOG: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?i)daemon-[^\\/\s"']*\.log(?-u:\b)"#));
static LOGS_END: LazyLock<Regex> = LazyLock::new(|| pattern("(?i)logs/?$"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

pub struct BrokerLogGate;

struct Hit {
    logs: Vec<String>,
    follows: bool,
}

fn unquote(word: &str) -> &str {
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    word.strip_suffix(['"', '\'']).unwrap_or(word)
}

fn follows(tool: &str, flag: &str) -> bool {
    match tool {
        "tail" => TAIL_FOLLOW.is_match(flag),
        "get-content" | "gc" => flag.eq_ignore_ascii_case("-wait"),
        _ => false,
    }
}

fn judge(segment: &str) -> Option<Hit> {
    let words: Vec<&str> = segment.split(jstext::is_space).filter(|w| !w.is_empty()).collect();
    let tool = words.first()?.rsplit('/').next().unwrap_or("").to_lowercase();
    if !READ_TOOL.is_match(&tool) {
        return None;
    }
    let logs: Vec<String> = words[1..].iter().map(|w| unquote(w)).filter(|w| LOGS_PATH.is_match(w)).map(str::to_string).collect();
    if logs.is_empty() {
        return None;
    }
    let follows = words[1..].iter().any(|w| follows(&tool, w));
    let broad = logs.iter().any(|w| DAEMON_LOG.is_match(w) || w.contains(['*', '?']) || LOGS_END.is_match(w));
    (follows || broad).then_some(Hit { logs, follows })
}

fn message(call: &Call, hit: &Hit) -> String {
    let dir = broker_dir(&call.kit_root);
    let verb = if hit.follows { "following" } else { "searching" };
    [
        String::new(),
        format!("BLOCKED: {verb} the broker log ({}).", hit.logs[0]),
        "The pipeline outlives the shell that started it and polls the disk until someone kills it. The broker already reports what you are watching for:".into(),
        format!("  - one job:        node {dir}/wait.mjs <id> --root <checkout>"),
        "  - next landing / suite run / any finished job, all lanes:".into(),
        format!("                    node {dir}/watch.mjs --root <checkout> --for landing|suite|any [--timeout 540] [--since <ISO>]"),
        format!("  - health, queue, last suite:  node {dir}/broker.mjs status --root <checkout>"),
        "A one-shot read of ONE job log (logs/<job>-<n>.log) is allowed.".into(),
        String::new(),
    ]
    .join("\n")
}

impl Check for BrokerLogGate {
    fn name(&self) -> &'static str {
        "broker-log-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = jstext::trim(call.payload.command());
        // Every refusal needs a path under a logs folder in the command.
        if !command.to_ascii_lowercase().contains("logs") || !call.adopted() {
            return Ok(Answer::pass());
        }
        let marks = marker_excluded_lines(command, CHECK_ID);
        if marks.whole_file || !marks.lines.is_empty() {
            return Ok(Answer::pass());
        }
        let parts = segments(command, "");
        if parts.ambiguous() && READ_TOOL_WORD.is_match(command) {
            if let Some(found) = LOGS_PATH.find(command) {
                let hit = Hit { logs: vec![found.as_str().to_string()], follows: false };
                return Ok(Answer::refuse(format!("{}{AMBIGUOUS_MESSAGE}\n{}", message(call, &hit), exclude_footer(CHECK_ID, &call.transcript()))));
            }
        }
        for segment in &parts.parts {
            let Some(hit) = judge(&segment.text) else { continue };
            if hit.logs.iter().all(|log| call.excluded(CHECK_ID, log)) {
                continue;
            }
            return Ok(Answer::refuse(message(call, &hit) + &exclude_footer(CHECK_ID, &call.transcript())));
        }
        Ok(Answer::pass())
    }
}
