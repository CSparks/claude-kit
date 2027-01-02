//! The work store, project registry, configuration, session and turn state the hooks read and write.

pub mod board;
pub mod cache;
pub mod dispatch;
pub mod frameworks;
pub mod questions;
pub mod tickets;
pub mod transcript;

pub mod js;

pub mod agent_files;
pub mod agent_reconcile;
pub mod agent_size;
pub mod block_triage;
pub mod closure_scans;
pub mod command;
pub mod comments;
pub mod config;
pub mod difficulty;
pub mod exclusions;
pub mod folder_names;
pub mod framework_store;
#[cfg(test)]
mod keyless_framework_tests;
pub mod git_state;
pub mod governs;
pub mod history_blobs;
pub mod kit_data;
pub mod maintenance_log;
pub mod reminders;
pub mod rules;
pub mod session;
pub mod session_identity;
pub mod store_link;
pub mod store_write;
pub mod subagent_transcript;
pub mod unbounded;
pub mod unchecked_handbacks;
pub mod unserved;
pub mod write_policy;

pub mod agent_claims;
pub mod agent_gate_guide;
pub mod checkout_holder;
pub mod hook_limits;
pub mod ignore_state;
pub mod kit_checkout;
pub mod registry;
pub mod runtime_pin;
pub mod session_overlap;
pub mod t_session;
pub mod store_writes;
pub mod tool_writes;
pub mod turn_state;
pub mod writer_env;
