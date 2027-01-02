//! Build slots and cargo's own facts: scope, targets, metadata, write windows and submissions.

pub mod admitted_edit;
pub mod broker_dir;
pub mod broker_wait_state;
pub mod build_grant;
pub mod build_inputs;
pub mod build_log;
pub mod build_slot_dir;
pub mod build_slot_store;
pub mod build_width;
pub mod to_compile;
pub mod build_write_hold;
pub mod cargo_build_kinds;
pub mod cargo_metadata_read;
pub mod cargo_scope;
pub mod cargo_scope_dirs;
pub mod cargo_targets;
pub mod collapse_repeats;
pub mod command_text;
pub mod edit_place;
pub mod finished_ack;
pub mod git;
pub mod grant_turn;
pub mod iso_time;
pub mod landed_edits;
pub mod queue_order;
pub mod readout;
pub mod slot_write;
pub mod submissions;
pub mod subtree;
pub mod test_module;
pub mod tree_hold;
pub mod wait_limits;
pub mod wait_reason;
pub mod write_window;

#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_holes;
#[cfg(test)]
mod tests_place;
#[cfg(test)]
mod tests_pure;
#[cfg(test)]
mod tests_queue;
#[cfg(test)]
mod tests_support;
