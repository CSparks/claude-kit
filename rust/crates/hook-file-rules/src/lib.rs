//! Rules several hooks share about files and the commands that change them: crates left broken, the document tree,
//! hand writes to the work store, branch operations, submodule pins and commit message files. One module
//! per JavaScript file of `hooks/lib` or `scripts`, under the same name.
//!
//! Nothing here reads the process: the environment, the clock, the platform and the working directory arrive as
//! arguments.

pub mod branch_ops;
pub mod broken_crates;
pub mod code_graph_families;
pub mod crate_checks;
pub mod crate_folder_gate;
pub mod data_repo;
pub mod doc_tree;
pub mod git_refs;
pub mod gitlinks;
pub mod message_file_owner;
pub mod module_lines;
pub mod push_drift;
pub mod push_hooks;
pub mod push_pins;
pub mod python_stdin;
pub mod store_write_gate;
pub mod store_write_verb;
pub mod unreachable_source;

mod pattern;
