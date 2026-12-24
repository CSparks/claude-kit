//! The store half of hooks/dispatch-broker.mjs: the paths a brief declares and the refusal text. Finding the live lane
//! reads the broker's configuration and locks, which live above this crate.

use kit_base::jspath::{self, Style};

pub const BROKER_OWNED_CHECK: &str = "broker-owned-tree";

/// The repo-relative paths a brief declares with `[paths: a, b]`, or None when it declares none.
pub fn declared_paths(prompt: &str, tree: &str) -> Option<Vec<String>> {
    todo!()
}

/// The daemon holding a lane's lock, and where that lane lives.
pub struct OwnedTree<'a> {
    pub agent: &'a str,
    pub tree: &'a str,
    pub pid: i64,
    /// Empty for the root lane.
    pub lane: &'a str,
    /// Empty for `<tree>/target/broker`.
    pub home: &'a str,
    pub footer: &'a str,
}

pub fn broker_owned_message(owned: &OwnedTree) -> String {
    let OwnedTree { agent, tree, pid, lane, home, footer } = *owned;
    let named = if lane.is_empty() { "root lane".to_string() } else { format!("lane {lane}") };
    let home = if home.is_empty() { jspath::join(Style::native(), &[tree, "target", "broker"]) } else { home.to_string() };
    let short = if lane.is_empty() { "root" } else { lane };
    [
        format!("BLOCKED: a broker daemon owns this working tree (pid {pid}, {named}, {home})."),
        format!("  agent: {agent}   tree: {tree}"),
        String::new(),
        format!("The {short} lane's daemon is the only writer of its build files: it applies patches, builds, tests and lands them."),
        "A second writer would race it for HEAD, the index and the files.".to_string(),
        String::new(),
        "A writer whose brief touches no build input of a live lane (.rs, Cargo.toml, Cargo.lock, .cargo/config*,".to_string(),
        "rust-toolchain*, include!() targets) is admitted: declare its paths in the prompt as".to_string(),
        "[paths: docs/x.md, rapid-game/crates/y.rs]. Another lane, or another checkout, never blocks it.".to_string(),
        String::new(),
        "Fix: dispatch the read-only `claude-kit:patch-worker` (it submits patches to the daemon and".to_string(),
        "waits for results; any number run in parallel; it may write envelope files under the session".to_string(),
        "scratchpad or temp dir, never in this tree), or stop the daemon first. Only on the".to_string(),
        "maintainer's words: include [maintainer-asked-parallel: <his words>] in the prompt.".to_string(),
        String::new(),
        footer.to_string(),
    ]
    .join("\n")
}
