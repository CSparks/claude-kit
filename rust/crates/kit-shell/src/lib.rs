//! Reading of Bash and PowerShell commands, as far as the hooks need it: the split into segments, the command word, and
//! what a search names.

pub mod backtick_span;
pub mod command_lead;
pub mod command_leads;
pub mod data_command;
pub mod deeper_commands;
pub mod folder_moves;
pub mod git_subcommand;
pub mod hits;
pub mod inert;
pub mod inert_heredoc;
pub mod js;
pub mod judges;
pub mod lands_outside_repo;
pub mod lead_command_walk;
pub mod nested_quotes;
pub mod redirection_operator;
pub mod runner_texts;
pub mod substitution_unread;
pub mod continued_lines;
pub mod shell_cwd;
pub mod shell_lexer;
pub mod shell_lexer_rules;
pub mod shell_lexer_spans;
pub mod shell_options;
pub mod shell_segments;
pub mod source_path;
pub mod temp_variables;
