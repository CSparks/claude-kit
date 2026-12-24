//! The absolute `scripts/broker` directory of the kit the hooks run from (hooks/lib/broker-dir.mjs).

use kit_base::jspath::{self, Style};

/// `kit_root` joined with `scripts/broker`, in forward slashes: what a block message prints.
pub fn broker_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "scripts", "broker"]).replace('\\', "/")
}
