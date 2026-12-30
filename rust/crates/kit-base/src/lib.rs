//! Paths, files, processes, time and session identity shared by every hook.
//!
//! One module per JavaScript file under `hooks/lib` and `scripts`, plus `env`, `clock`, `jsjson`, `jspath` and
//! `jstext`, which carry what Node gave the JavaScript for free. Nothing here reads the process working directory or
//! keeps state for a session: the directory, environment and clock arrive as arguments, and every path argument is
//! absolute.

pub mod change_time;
pub mod clock;
pub mod command_lines;
pub mod detached;
pub mod env;
pub mod jsjson;
pub mod jspath;
pub mod jstext;

pub mod event_facts;
pub mod exec;
pub mod excluded_trees;
pub mod exit_signal;
pub mod file_memo;
pub mod gate_dry_flag;
pub mod git_index;
pub mod guarded_delete;
pub mod hook_transcript;
pub mod identity;
pub mod ids;
pub mod is_main;
pub mod iso_time;
pub mod kit_command;
pub mod local_date;
pub mod local_files;
pub mod local_path;
pub mod msys_path;
pub mod paths;
pub mod percent;
pub mod private_dir;
pub mod process_end;
pub mod process_info;
pub mod process_table;
pub mod published_link;
pub mod quiet_work;
pub mod repo_fs;
pub mod repo_git;
pub mod runner;
pub mod runtime_path;
pub mod served_mark;
pub mod short_names;
pub mod start;
pub mod stat_cache;
pub mod shared_run;
pub mod stdin;
pub mod subagent_id;
pub mod time;
pub mod tree_state;
pub mod tree_stop;
pub mod tree_walk;
pub mod whole_write;

pub use clock::Clock;
pub use env::Env;
