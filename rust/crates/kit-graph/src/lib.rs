//! `code-graph`: which file defines a name, what a file defines, who calls a name and who imports a file, read from the
//! source of a repo and of the framework submodules it holds.
//!
//! Every call reads the files as they are now; nothing is kept between calls.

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
