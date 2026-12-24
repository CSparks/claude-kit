//! Reading of Bash and PowerShell commands: what a command runs, reads, writes and deletes.

pub mod backtick_span;
pub mod command_lead;
pub mod command_leads;
pub mod data_command;
pub mod git_subcommand;
pub mod hits;
pub mod inert;
pub mod inert_heredoc;
pub mod js;
pub mod judges;
pub mod lands_outside_repo;
pub mod lead_command_walk;
pub mod move_lines_args;
pub mod move_lines_plan;
pub mod redirection_operator;
pub mod runner_texts;
pub mod shell_cwd;
pub mod shell_lexer;
pub mod shell_lexer_rules;
pub mod shell_lexer_spans;
pub mod shell_options;
pub mod shell_segments;
pub mod source_path;
pub mod substitution_unread;
pub mod targets;
pub mod temp_variables;
