//! What the broker-wait gate remembers about one subagent (hooks/lib/broker-wait-state.mjs).

use std::sync::LazyLock;

use kit_store::tool_writes::hash_of;
use regex::Regex;

const DIGEST_CHARS: usize = 12;

static NOT_STARTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)Cannot find module|ERR_MODULE_NOT_FOUND|MODULE_NOT_FOUND|command not found|is not recognized as|The system cannot find the (?:path|file)")
});
static JOB_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)j-[0-9a-z]+-[0-9a-z]+(?-u:\b)"));
static JOB_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^["']?j-[0-9a-z]+-[0-9a-z]+["']?$"#));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

/// The turn-state slot holding one agent's waits and submits.
pub fn wait_slot(agent: &str) -> String {
    let safe: String = agent
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_string() } else { "_".repeat(c.len_utf16()) })
        .collect();
    format!("brokerwait-{safe}")
}

/// The job a broker call's words name, empty when none does.
pub fn job_id<'a>(words: &[&'a str]) -> &'a str {
    words.iter().copied().find(|w| JOB_WORD.is_match(w)).unwrap_or("")
}

/// A short hash identifying a submit command.
pub fn digest(text: &str) -> String {
    hash_of(text.as_bytes())[..DIGEST_CHARS].to_string()
}

/// Whether a failed command's output shows the script never ran.
pub fn never_started(error: &str) -> bool {
    NOT_STARTED.is_match(error)
}

/// Whether the output names a broker job id.
pub fn has_job_id(text: &str) -> bool {
    JOB_ID.is_match(text)
}
