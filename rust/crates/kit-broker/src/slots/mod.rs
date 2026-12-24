//! Build slots and cargo's own facts: scope, targets, metadata, write windows and submissions.

pub mod broker_dir;
pub mod broker_wait_state;
pub mod build_inputs;
pub mod build_slot_dir;
pub mod build_slot_store;
pub mod build_write_hold;
pub mod cargo_build_kinds;
pub mod cargo_metadata_read;
pub mod cargo_scope;
pub mod cargo_scope_dirs;
pub mod cargo_targets;
pub mod collapse_repeats;
pub mod finished_ack;
pub mod git;
pub mod iso_time;
pub mod submissions;
pub mod subtree;
pub mod wait_limits;
pub mod write_window;

mod sha1_hex;
mod spawn;

#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_holes;
#[cfg(test)]
mod tests_pure;
#[cfg(test)]
mod tests_support;
