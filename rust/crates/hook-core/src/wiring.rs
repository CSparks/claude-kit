//! Which checks answer an event, in the order their texts are read. [`WIRING`] is the frozen JavaScript wiring,
//! `hooks/legacy/hooks.json`, with its shell line expanded, and `tests/javascript.rs` holds it to that file: a hook or a
//! line added since goes in [`RUST_ONLY`], never here. [`REPLACED`] and [`RETIRED`] say what the Rust hooks leave out,
//! and [`hooks_for`] gives what runs. `hooks/wiring-table.mjs` is printed from it for the JavaScript tests.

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

/// Hooks with no line in the JavaScript wiring. They come after those that have one.
const RUST_ONLY: &[(Event, &str, &str)] = &[
    (Event::PreToolUse, SHELL, "destructive-gate"),
    (Event::PreToolUse, SHELL, "shell-hold"),
    (Event::PostToolUse, SHELL, "shell-hold"),
    // A compile that failed is noted too, not only one whose call exited zero.
    (Event::PostToolUseFailure, SHELL, "crate-check"),
    (Event::PostToolUseFailure, SHELL, "shell-hold"),
    (Event::PreToolUse, "Bash|PowerShell|Read|Grep", "clean-room-gate"),
    (Event::PreToolUse, "SubagentHandback", "crate-check-handback"),
    (Event::PreToolUse, "SubagentHandback", "kept-message"),
    (Event::PreToolUse, "Write|Edit|Bash|PowerShell", "live-wiring"),
    // It marks the session as heard from. Not on every tool: that would send the service calls no check reads.
    (Event::PreToolUse, "Bash|PowerShell|Write|Edit|Read", "gates-off-notice"),
    (Event::PostToolUse, SHELL, "embed-list"),
    (Event::PostToolUse, ANY, "gates-off-notice"),
    (Event::UserPromptSubmit, ANY, "gates-off-notice"),
    (Event::SessionStart, ANY, "gates-off-notice"),
    (Event::PostToolUse, ANY, "design-rulings-notice"),
    (Event::UserPromptSubmit, ANY, "design-rulings-notice"),
    (Event::PreToolUse, AGENTS, "framework-map-notice"),
    (Event::PostToolUse, ANY, "framework-map-notice"),
    (Event::UserPromptSubmit, ANY, "framework-map-notice"),
    (Event::PreToolUse, "Bash|PowerShell|Write|Edit|NotebookEdit|Read|Task|Agent|AskUserQuestion|request_user_input", "rules-notice"),
    (Event::PostToolUse, AGENTS, "rules-notice"),
    (Event::UserPromptSubmit, ANY, "rules-notice"),
    (Event::PostToolUse, ANY, "quiet-agent-notice"),
    (Event::PostToolUse, ANY, "kept-message"),
    (Event::SubagentStop, ANY, "kept-message"),
    (Event::UserPromptSubmit, ANY, "quiet-agent-notice"),
    (Event::PostToolUse, ANY, "agent-size-notice"),
    (Event::UserPromptSubmit, ANY, "agent-size-notice"),
    // After quiet-agent-notice: the order to resume is the last thing the prompt carries.
    (Event::UserPromptSubmit, ANY, "accidental-stop"),
];

/// A JavaScript hook that gets no port for these tools, and the hooks that do its work there (KIT-D219).
pub struct Replaced {
    pub hook: &'static str,
    pub tools: &'static str,
    pub by: &'static [&'static str],
}

pub const REPLACED: &[Replaced] = &[
    Replaced { hook: "source-shell-gate", tools: SHELL, by: &["destructive-gate", "hand-write-detect"] },
    Replaced { hook: "tree-delete-gate", tools: SHELL, by: &["destructive-gate"] },
    Replaced { hook: "store-shell-gate", tools: SHELL, by: &["hand-write-detect"] },
    Replaced { hook: "legacy-freeze-gate", tools: SHELL, by: &["hand-write-detect"] },
];

/// JavaScript hooks that run no more in Rust, and need no port: `lint` and `jscpd` (KIT-D223, KIT-D224), whose findings
/// no agent saw, `code-graph` (KIT-D225), whose map nobody read, the two that refreshed the database, which
/// `kit-cache-watch` keeps level with the files (KIT-D222), and the rider that started the web page's two Node servers: the
/// hook service serves the page (KIT-D249).
pub const RETIRED: &[&str] = &["lint", "jscpd", "code-graph", "hydrate-cache", "git-pull-hydrate", "web-ui-ensure"];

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

/// The JavaScript wiring.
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

fn rust_only() -> impl Iterator<Item = Wired> {
    RUST_ONLY.iter().map(|&(event, matcher, hook)| Wired { event, matcher, hook, rules_apart: false })
}

/// The lines of the table with those only Rust has, replaced and retired hooks included.
pub fn every_line() -> impl Iterator<Item = Wired> {
    wired().chain(rust_only())
}

/// Its work is done elsewhere or by nobody.
fn has_left(hook: &str, subject: &str) -> bool {
    RETIRED.contains(&hook) || REPLACED.iter().any(|one| one.hook == hook && matches(one.tools, subject))
}

/// The hooks that run on an event, in order. `subject` is the tool of a tool event and the source of a SessionStart.
pub fn hooks_for(event: Event, subject: &str) -> Vec<Wired> {
    every_line().filter(|w| w.event == event && matches(w.matcher, subject) && !has_left(w.hook, subject)).collect()
}

/// True for a hook that some event runs, under its own line.
pub fn runs_somewhere(hook: &str) -> bool {
    let everywhere = |w: &Wired| w.matcher.split('|').all(|tool| has_left(w.hook, tool));
    every_line().any(|w| w.hook == hook && !everywhere(&w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::riders::RIDERS;

    fn names(event: Event, subject: &str) -> Vec<&'static str> {
        hooks_for(event, subject).into_iter().map(|w| w.hook).collect()
    }

    #[test]
    fn a_plain_matcher_names_whole_tools_and_a_pattern_is_searched() {
        assert_eq!(names(Event::PreToolUse, "Workflow"), ["workflow-gate"]);
        assert_eq!(names(Event::PreToolUse, "WorkflowX"), [""; 0]);
        assert_eq!(
            names(Event::PostToolUse, "mcp__plugin_context7__query-docs"),
            ["broken-crate-notice", "context7-ledger", "gates-off-notice", "design-rulings-notice", "framework-map-notice", "quiet-agent-notice", "kept-message", "agent-size-notice"]
        );
        assert_eq!(names(Event::SubagentStart, ""), ["subagent-gate-guide"]);
    }

    #[test]
    fn a_replaced_hook_leaves_its_tools_to_hooks_that_run_there() {
        for replaced in REPLACED {
            assert!(wired().any(|w| w.hook == replaced.hook), "{} is no JavaScript hook", replaced.hook);
            for tool in replaced.tools.split('|') {
                let before = names(Event::PreToolUse, tool);
                assert!(!before.contains(&replaced.hook) && replaced.by.iter().all(|hook| before.contains(hook)), "{} on {tool}", replaced.hook);
            }
        }
        assert!(names(Event::PreToolUse, "Edit").contains(&"legacy-freeze-gate") && runs_somewhere("legacy-freeze-gate"));
        assert!(runs_somewhere("destructive-gate") && !runs_somewhere("tree-delete-gate"));
    }

    #[test]
    fn a_retired_hook_runs_nowhere_and_is_missed_by_no_event() {
        for hook in RETIRED {
            assert!(!runs_somewhere(hook) && !RIDERS.iter().any(|rider| rider.carrier == *hook), "{hook}");
        }
        assert_eq!(names(Event::PostToolUse, "Edit")[..2], ["tool-write-record", "ingest-data"]);
        assert!(!names(Event::Stop, "").contains(&"code-graph"));
    }

    #[test]
    fn a_rust_only_line_has_none_for_its_event_in_the_javascript_wiring() {
        assert!(rust_only().all(|w| !wired().any(|theirs| (theirs.event, theirs.hook) == (w.event, w.hook))));
    }

    #[test]
    fn a_session_start_after_compaction_adds_its_own_hook() {
        assert!(!names(Event::SessionStart, "startup").contains(&"gate-digest"));
        let after = hooks_for(Event::SessionStart, "compact");
        assert!(after.iter().any(|w| w.hook == "gate-digest" && w.rules_apart));
    }
}
