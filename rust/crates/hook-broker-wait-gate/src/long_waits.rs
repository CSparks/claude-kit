//! Shell statements that park a subagent on a clock or a process (hooks/lib/long-waits.mjs, KIT-D115).

use std::sync::LazyLock;

use regex::Regex;

const MAX_SLEEP_S: f64 = 10.0;
const MS_PER_S: f64 = 1000.0;
const NUMBER: &str = r"([0-9]+(?:\.[0-9]+)?)";
const AT_COMMAND: &str = r#"(?:^|[;&|("'\n]|(?-u:\b)do(?-u:\b)|(?-u:\b)then(?-u:\b))\s*"#;

static SLEEP: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?i){AT_COMMAND}(?:sleep|start-sleep)\s+(?:-(?:seconds|s)\s+)?{NUMBER}(?-u:\b)(\s*ms)?")));
static SLEEP_MS: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?i){AT_COMMAND}start-sleep\s+-(?:milliseconds|ms)\s+{NUMBER}")));
static WAIT_ON_PROCESS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?-u:\b)(?:wait-process|wait-job|wait-event)(?-u:\b)|(?-u:\b)timeout\s+/t(?-u:\b)"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

/// The longest duration a pattern finds. A number followed by `ms` is no number of seconds.
fn longest(found: &Regex, text: &str, scale: f64) -> f64 {
    found
        .captures_iter(text)
        .filter(|c| c.get(2).is_none())
        .filter_map(|c| c[1].parse::<f64>().ok())
        .fold(0.0, |most, n| f64::max(most, n / scale))
}

/// `shell` is the command with data arguments and inline code already removed.
pub fn long_waits(shell: &str) -> Vec<String> {
    let mut found = Vec::new();
    let seconds = f64::max(longest(&SLEEP, shell, 1.0), longest(&SLEEP_MS, shell, MS_PER_S));
    if seconds > MAX_SLEEP_S {
        found.push(format!("a sleep of {seconds} s: a subagent never waits on a clock (over {MAX_SLEEP_S} s)"));
    }
    if WAIT_ON_PROCESS.is_match(shell) {
        found.push("Wait-Process, Wait-Job or timeout /t: a subagent never waits on a process".to_string());
    }
    found
}
