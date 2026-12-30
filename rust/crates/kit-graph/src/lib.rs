//! `code-graph`: which file defines a name, what a file defines, who calls a name and who imports a file, read from the
//! source of a repo and of the framework submodules it holds.
//!
//! Every call answers from the files as they are now. What a file holds is kept in the process and on disk,
//! and read again once the file has changed.

pub mod codemap;
mod command;
mod crates;
pub mod extract;
pub mod graph;
mod memory;
mod precise;
mod resolve;
mod rust_paths;
mod sources;
mod stored;

pub use command::run;

/// Gives back the memory of the projects nobody asked about in the last hour.
pub fn drop_unused(now_ms: i64) {
    memory::MEMORY.drop_unused(now_ms);
}
