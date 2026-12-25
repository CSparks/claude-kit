//! Which checks answer an event, in the order their texts are read: `hooks/hooks.json` with its shell line expanded
//! (hooks/lib/shared-run/shell-checks-list.mjs). `tests/wiring.rs` compares this table with the JavaScript's.

use std::sync::LazyLock;

use regex::Regex;

use crate::payload::Event;

const SHELL: &str = "Bash|PowerShell";
const FILES: &str = "Write|Edit";
const AGENTS: &str = "Task|Agent";
const QUESTIONS: &str = "AskUserQuestion|request_user_input";
const ANY: &str = "";

/// The hooks whose line carries `--rules-apart`: the standing rules reach the session through a hook of their own.
const RULES_APART: [(Event, &str); 2] = [(Event::SessionStart, "orient"), (Event::SessionStart, "gate-digest")];

/// Event, matcher (`ANY` for none), script names without `.mjs`.
const WIRING: &[(Event, &str, &[&str])] = &[
    (Event::PreToolUse, FILES, &["pre-write", "tree-liveness", "holder-beat"]),
    (Event::PreToolUse, "Write|Edit|NotebookEdit|Bash|PowerShell", &["legacy-freeze-gate"]),
    (Event::PreToolUse, SHELL, &["commit-gate"]),
    (Event::PreToolUse, "Write|Edit|Bash|PowerShell", &["registry-guard"]),
    (Event::PreToolUse, SHELL, &["branch-guard", "worktree-guard"]),
    (Event::PreToolUse, "Bash|PowerShell|Grep", &["query-gate"]),
    (
        Event::PreToolUse,
        SHELL,
        &[
            "store-shell-gate",
            "source-shell-gate",
            "tree-delete-gate",
            "python-stdin-gate",
            "test-exe-in-place-gate",
            "license-guard",
            "upstream-gate",
            "progress",
            "shell-writes",
            "hand-write-detect",
        ],
    ),
    (Event::PreToolUse, "Read|Bash|PowerShell", &["wait-poll"]),
    (Event::PreToolUse, "Bash|PowerShell|Monitor", &["broker-log-gate"]),
    (Event::PreToolUse, SHELL, &["broker-wait-gate", "broker-agent-tag", "build-wrap", "claims-release-gate"]),
    (Event::PreToolUse, QUESTIONS, &["question-gates"]),
    (Event::PreToolUse, "ExitPlanMode", &["plan-exit-gate"]),
    (Event::PreToolUse, AGENTS, &["dispatch-guard", "dispatch-label"]),
    (Event::PreToolUse, "Bash|PowerShell|Monitor", &["row-tag"]),
    (Event::PreToolUse, "Workflow", &["workflow-gate"]),
    (Event::PreToolUse, "SendMessage", &["resume-check"]),
    (Event::PostToolUse, FILES, &["tool-write-record", "lint", "jscpd", "ingest-data", "plan-notice", "workspace-crate-guard"]),
    (Event::PostToolUse, AGENTS, &["agent-roster", "receipt-note", "landed-notice"]),
    (Event::PostToolUse, "SendMessage", &["landed-notice"]),
    (Event::PostToolUse, "TaskStop", &["agent-roster"]),
    (
        Event::PostToolUse,
        SHELL,
        &["git-pull-hydrate", "commit-stamp", "shell-writes", "hand-write-detect", "crate-check", "receipt-note", "progress", "orphan-reaper"],
    ),
    (Event::PostToolUse, ANY, &["broken-crate-notice"]),
    (Event::PostToolUse, "Bash|PowerShell|Grep|Glob", &["search-telemetry"]),
    (Event::PostToolUse, "mcp__.*context7", &["context7-ledger"]),
    (Event::PostToolUse, QUESTIONS, &["question-brief-audit"]),
    (Event::PostToolUseFailure, FILES, &["tool-write-record"]),
    (Event::PostToolUseFailure, SHELL, &["broker-wait-release", "hand-write-detect"]),
    (Event::UserPromptSubmit, ANY, &["capture-prompt", "big-ask-nudge", "handback-directive", "landed-notice"]),
    (Event::SessionStart, ANY, &["rules-start", "orient", "housekeeping", "review-lapse", "orphan-reaper", "framework-pin"]),
    (Event::SessionStart, "compact", &["gate-digest"]),
    (Event::PreCompact, ANY, &["flush"]),
    (Event::SubagentStart, ANY, &["subagent-gate-guide"]),
    (Event::SubagentStop, ANY, &["agent-roster", "crate-check", "progress", "orphan-reaper"]),
    (
        Event::Stop,
        ANY,
        &[
            "housekeeping",
            "flush",
            "sync-data",
            "request-gate",
            "question-brief-audit",
            "prose-ask-gate",
            "bare-id-gate",
            "process-failure-dispatch",
            "red-test-dispatch",
            "open-fault-dispatch",
            "framework-drift-stop",
            "code-graph",
            "hydrate-cache",
            "kit-bug-dispatch-gate",
            "successor-gate",
            "land-alert",
            "orphan-reaper",
            "progress",
        ],
    ),
];

/// One hook on one event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wired {
    pub event: Event,
    /// What the hook answers to; "" is everything.
    pub matcher: &'static str,
    /// The script's name without `.mjs`.
    pub hook: &'static str,
    pub rules_apart: bool,
}

pub fn wired() -> impl Iterator<Item = Wired> {
    WIRING.iter().flat_map(|&(event, matcher, hooks)| {
        hooks.iter().map(move |&hook| Wired { event, matcher, hook, rules_apart: RULES_APART.contains(&(event, hook)) })
    })
}

fn is_plain(matcher: &str) -> bool {
    matcher.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'|'))
}

/// The matchers of the table that are patterns.
static PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    let patterns = WIRING.iter().map(|(_, matcher, _)| *matcher).filter(|matcher| !is_plain(matcher));
    patterns.map(|matcher| (matcher, Regex::new(matcher).expect("a fixed pattern"))).collect()
});

/// A matcher of plain names is a list of whole names; any other is a pattern found anywhere in the name.
fn matches(matcher: &str, name: &str) -> bool {
    if matcher.is_empty() {
        return true;
    }
    if is_plain(matcher) {
        return matcher.split('|').any(|word| word == name);
    }
    PATTERNS.iter().any(|(text, pattern)| *text == matcher && pattern.is_match(name))
}

/// The hooks of an event in order. `subject` is the tool of a tool event and the source of a SessionStart.
pub fn hooks_for(event: Event, subject: &str) -> Vec<Wired> {
    wired().filter(|w| w.event == event && matches(w.matcher, subject)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(event: Event, subject: &str) -> Vec<&'static str> {
        hooks_for(event, subject).into_iter().map(|w| w.hook).collect()
    }

    #[test]
    fn a_plain_matcher_names_whole_tools_and_a_pattern_is_searched() {
        assert_eq!(names(Event::PreToolUse, "Workflow"), ["workflow-gate"]);
        assert_eq!(names(Event::PreToolUse, "WorkflowX"), [""; 0]);
        assert_eq!(names(Event::PostToolUse, "mcp__plugin_context7__query-docs"), ["broken-crate-notice", "context7-ledger"]);
        assert_eq!(names(Event::SubagentStart, ""), ["subagent-gate-guide"]);
    }

    #[test]
    fn a_session_start_after_compaction_adds_its_own_hook() {
        assert!(!names(Event::SessionStart, "startup").contains(&"gate-digest"));
        let digest = hooks_for(Event::SessionStart, "compact").pop().unwrap();
        assert!(digest.hook == "gate-digest" && digest.rules_apart);
    }
}
