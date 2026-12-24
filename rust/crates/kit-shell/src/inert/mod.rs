//! Text inside a command that runs nothing: quoted code, heredoc bodies, prose, and the kit's own calls.

pub mod git_call_policy;
pub mod git_run_commands;
pub mod git_safe_options;
pub mod guard;
pub mod heredoc_split;
pub mod inert_code_body;
pub mod inert_spans;
pub mod kit_led;
pub mod kit_runtime_script;
pub mod move_lines_call;
pub mod node_args;
pub mod own_q_call;
pub mod prose_segments;
pub mod shell_capable_code;
pub mod shell_substitutions;
pub mod shell_variables;
