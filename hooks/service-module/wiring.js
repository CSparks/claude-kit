// What the module has to know of the hooks, made from rust/crates/hook-core (src/wiring.rs, src/payload.rs):
// `cargo test -p hook-service --test module_events` prints this file when the two differ.

/** The tools the hooks of each tool event are wired to, null for every tool. */
export const WIRED_TOOLS = {
  PreToolUse: ['Agent', 'AskUserQuestion', 'Bash', 'Edit', 'ExitPlanMode', 'Grep', 'Monitor', 'NotebookEdit', 'PowerShell', 'Read', 'SendMessage', 'Task', 'Workflow', 'Write', 'request_user_input'],
  PostToolUse: null,
  PostToolUseFailure: ['Bash', 'Edit', 'PowerShell', 'Write'],
}

/** The events whose plain output reaches the agent. */
export const PLAIN_IS_CONTEXT = ['UserPromptSubmit', 'SessionStart']

/** The events with no way to give the agent a text but a refusal. */
export const NO_CONTEXT = ['PreCompact', 'SubagentStop', 'Stop']
