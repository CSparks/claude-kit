//! Whether a checkout tracks a Cargo workspace, the only kind a broker serves (scripts/broker/cargo-scope.mjs).

use kit_base::Env;

use super::git::git;

pub fn has_tracked_cargo(root: &str, env: &Env) -> bool {
    let listed = git(&["ls-files", "-z", "--", "Cargo.toml", "**/Cargo.toml"], root, env);
    listed.code == 0 && !listed.out.is_empty()
}
