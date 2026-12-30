//! `code-graph`: which file defines a name, what a file defines, who calls a name and who imports a file, read from the
//! source of a repo and of the framework submodules it holds.
//!
//! Every call answers from the files as they are now. What a file holds is kept in the process and read again once the file
//! has changed, so the kit's service answers the next question faster.

pub mod codemap;
mod command;
mod crates;
pub mod extract;
pub mod graph;
mod precise;
mod resolve;
mod rust_paths;
mod sources;

pub use command::run;
