//! Where the machine build budget lives on disk (scripts/broker/build-slot-dir.mjs).

use kit_base::jspath::{self, Style};
use kit_base::Env;

pub const SLOT_DIR_ENV: &str = "CLAUDE_KIT_BUILD_SLOT_DIR";

pub fn slot_dir(env: &Env) -> String {
    match env.non_empty(SLOT_DIR_ENV) {
        Some(dir) => dir.to_string(),
        None => jspath::join(Style::native(), &[&env.home_dir(), ".claude", "claude-kit-build-slots"]),
    }
}

/// The arrival-order tickets under a slot directory.
pub fn queue_dir(dir: &str) -> String {
    jspath::join(Style::native(), &[dir, "queue"])
}
