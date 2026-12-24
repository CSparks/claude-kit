//! Marks the runtime copy a long-lived kit process was loaded from as in use (scripts/runtime-pin.mjs). A resident
//! process has no exit handler to rely on: the caller removes the mark with `unpin_runtime`.

/// Writes `<root>/.in-use/<pid>`; None when `root` is a repo checkout, not a runtime copy.
pub fn pin_runtime(root: &str, pid: u32, now_iso: &str) -> std::io::Result<Option<String>> {
    todo!()
}

pub fn unpin_runtime(mark: &str) {
    todo!()
}

/// The live pids that pinned `dir`.
pub fn live_users(dir: &str, alive: &dyn Fn(u32) -> bool) -> Vec<u32> {
    todo!()
}

/// The runtime sha `root` is named for, or "repo".
pub fn runtime_tag(root: &str) -> String {
    todo!()
}
