// Which hooks run on which event, for the tests, made from rust/crates/hook-core/src/wiring.rs:
// `cargo test -p hook-core --test wiring_table` prints this file when the two differ.
//
//   WIRING_TABLE -> [{ event, matcher, script, args }]    as wiredHooks gives them; matcher is undefined for every tool. A hook
//                                                         that Rust alone has is named as its port is, with no script behind it

const LINES = [
  ['PreToolUse', 'Write|Edit', 'pre-write, tree-liveness, holder-beat'],
  ['PreToolUse', 'Write|Edit|NotebookEdit', 'legacy-freeze-gate'],
  ['PreToolUse', 'Bash|PowerShell', 'commit-gate'],
  ['PreToolUse', 'Write|Edit|Bash|PowerShell', 'registry-guard'],
  ['PreToolUse', 'Bash|PowerShell', 'branch-guard, worktree-guard'],
  ['PreToolUse', 'Bash|PowerShell|Grep', 'query-gate'],
  ['PreToolUse', 'Bash|PowerShell', 'python-stdin-gate, test-exe-in-place-gate, license-guard, upstream-gate, progress, shell-writes, hand-write-detect'],
  ['PreToolUse', 'Read|Bash|PowerShell', 'wait-poll'],
  ['PreToolUse', 'Bash|PowerShell|Monitor', 'broker-log-gate'],
  ['PreToolUse', 'Bash|PowerShell', 'broker-wait-gate, broker-agent-tag, build-wrap, claims-release-gate'],
  ['PreToolUse', 'AskUserQuestion|request_user_input', 'question-gates'],
  ['PreToolUse', 'ExitPlanMode', 'plan-exit-gate'],
  ['PreToolUse', 'Task|Agent', 'dispatch-guard, dispatch-label'],
  ['PreToolUse', 'Bash|PowerShell|Monitor', 'row-tag'],
  ['PreToolUse', 'Workflow', 'workflow-gate'],
  ['PreToolUse', 'SendMessage', 'resume-check'],
  ['PreToolUse', 'Bash|PowerShell', 'destructive-gate, shell-hold'],
  ['PreToolUse', 'Bash|PowerShell|Read|Grep', 'clean-room-gate'],
  ['PreToolUse', 'SubagentHandback', 'crate-check-handback, kept-message'],
  ['PreToolUse', 'Write|Edit|Bash|PowerShell', 'live-wiring'],
  ['PreToolUse', 'Bash|PowerShell|Write|Edit|Read', 'gates-off-notice'],
  ['PreToolUse', 'Task|Agent', 'framework-map-notice'],
  ['PreToolUse', 'Bash|PowerShell|Write|Edit|NotebookEdit|Read|Task|Agent|AskUserQuestion|request_user_input', 'rules-notice'],
  ['PostToolUse', 'Write|Edit', 'tool-write-record, ingest-data, plan-notice, workspace-crate-guard'],
  ['PostToolUse', 'Task|Agent', 'agent-roster, receipt-note, landed-notice'],
  ['PostToolUse', 'SendMessage', 'landed-notice'],
  ['PostToolUse', 'TaskStop', 'agent-roster'],
  ['PostToolUse', 'Bash|PowerShell', 'commit-stamp, shell-writes, hand-write-detect, crate-check, receipt-note, progress, orphan-reaper'],
  ['PostToolUse', '', 'broken-crate-notice'],
  ['PostToolUse', 'Bash|PowerShell|Grep|Glob', 'search-telemetry'],
  ['PostToolUse', 'mcp__.*context7', 'context7-ledger'],
  ['PostToolUse', 'AskUserQuestion|request_user_input', 'question-brief-audit'],
  ['PostToolUse', 'Bash|PowerShell', 'shell-hold, embed-list'],
  ['PostToolUse', '', 'gates-off-notice, design-rulings-notice, framework-map-notice'],
  ['PostToolUse', 'Task|Agent', 'rules-notice'],
  ['PostToolUse', '', 'quiet-agent-notice, kept-message, agent-size-notice'],
  ['PostToolUseFailure', 'Write|Edit', 'tool-write-record'],
  ['PostToolUseFailure', 'Bash|PowerShell', 'broker-wait-release, hand-write-detect, crate-check, shell-hold'],
  ['UserPromptSubmit', '', 'capture-prompt, big-ask-nudge, handback-directive, landed-notice, gates-off-notice, design-rulings-notice, framework-map-notice, rules-notice, quiet-agent-notice, agent-size-notice, accidental-stop'],
  ['SessionStart', '', 'rules-start, orient --rules-apart, housekeeping, review-lapse, orphan-reaper, framework-pin'],
  ['SessionStart', 'compact', 'gate-digest --rules-apart'],
  ['SessionStart', '', 'gates-off-notice'],
  ['PreCompact', '', 'flush'],
  ['SubagentStart', '', 'subagent-gate-guide'],
  ['SubagentStop', '', 'agent-roster, crate-check, progress, orphan-reaper, kept-message'],
  ['Stop', '', 'housekeeping, flush, sync-data, request-gate, question-brief-audit, prose-ask-gate, bare-id-gate, process-failure-dispatch, red-test-dispatch, open-fault-dispatch, framework-drift-stop, kit-bug-dispatch-gate, successor-gate, land-alert, orphan-reaper, progress'],
];

export const WIRING_TABLE = LINES.flatMap(([event, matcher, hooks]) => hooks.split(', ').map((hook) => {
  const [name, ...args] = hook.split(' ');
  return { event, matcher: matcher || undefined, script: `${name}.mjs`, args };
}));
