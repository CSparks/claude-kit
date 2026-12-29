//! The one definition of what a broker owns (scripts/broker/build-globs.mjs, KIT-D097).

use std::sync::LazyLock;

use crate::glob::Glob;

pub const PAUSE_GLOBS: [&str; 6] = [
    "**/*.rs",
    "**/Cargo.toml",
    "**/.cargo/config",
    "**/.cargo/config.toml",
    "**/rust-toolchain",
    "**/rust-toolchain.toml",
];
const LOCK_GLOB: &str = "**/Cargo.lock";

/// `PAUSE_GLOBS` plus Cargo.lock.
pub fn build_input_globs() -> impl Iterator<Item = &'static str> {
    PAUSE_GLOBS.into_iter().chain([LOCK_GLOB])
}

/// True when a repo-relative path is one a compile reads as code or configuration.
pub fn is_build_input(path: &str) -> bool {
    // Compiled once: a single edit is asked about several times over.
    static GLOBS: LazyLock<Vec<Glob>> = LazyLock::new(|| build_input_globs().map(Glob::new).collect());
    let path = path.replace('\\', "/");
    GLOBS.iter().any(|glob| glob.is_match(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_files_are_build_inputs_and_data_is_not() {
        for path in ["a.rs", "crates\\x\\src\\lib.rs", "Cargo.lock", "a/Cargo.toml", ".cargo/config.toml", "rust-toolchain"] {
            assert!(is_build_input(path), "{path}");
        }
        for path in ["README.md", "a.rhai", ".ai/x.md", "cargo.toml", "x.rs.bak"] {
            assert!(!is_build_input(path), "{path}");
        }
    }
}
