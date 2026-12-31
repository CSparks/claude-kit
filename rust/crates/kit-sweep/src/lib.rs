//! Keeps the build output of every drive under its cap and its free space over its floor.
//!
//! What counts against a cap is every profile folder on the drive, held, unverified and hand-kept content included. Past a
//! limit the items of a verified folder that is not held go, the least recently used first; a folder in use gives only its
//! compile cache, between two builds. Nothing is deleted unless the machine's storage settings say `enforce`.

pub mod background;
pub mod clear;
pub mod command;
pub mod discover;
pub mod drive_pass;
pub mod generations;
pub mod guard;
pub mod holds;
pub mod inventory;
pub mod last_use;
pub mod ledger;
pub mod lock;
pub mod machine;
pub mod plan;
pub mod prune;
pub mod readout;
pub mod roots;
pub mod safety;
pub mod spared;
pub mod stat;
pub mod survey;
pub mod sweep;
pub mod task;
pub mod told;
