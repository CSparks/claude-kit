//! The store half of hooks/dispatch-broker.mjs: the paths a brief declares and the refusal text. Finding the live lane
//! reads the broker's configuration and locks, which live above this crate.

use kit_base::jspath::{self, Style};
use kit_base::jstext;

use crate::tickets::gate_tokens::PATHS;

pub const BROKER_OWNED_CHECK: &str = "broker-owned-tree";

/// The repo-relative paths a brief declares with `[paths: a, b]`, or None when it declares none.
pub fn declared_paths(prompt: &str, tree: &str) -> Option<Vec<String>> {
    let found = PATHS.regex()?.captures(prompt)?;
    let slashed = jspath::slashed(tree);
    let root = format!("{}/", slashed.strip_suffix('/').unwrap_or(&slashed));
    let paths: Vec<String> = found
        .get(1)?
        .as_str()
        .split(|c: char| c == ',' || jstext::is_space(c))
        .filter(|p| !p.is_empty())
        .map(jspath::slashed)
        .map(|p| p.strip_prefix(&root).map(str::to_string).unwrap_or(p))
        .collect();
    Some(paths).filter(|p| !p.is_empty())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_paths_are_made_repo_relative() {
        assert_eq!(declared_paths("x [paths: C:\\t\\a.rs, docs/b.md] y", "C:\\t\\"), Some(vec!["a.rs".to_string(), "docs/b.md".to_string()]));
        assert_eq!(declared_paths("no tag", "/t"), None);
        assert_eq!(declared_paths("[paths: , ]", "/t"), None);
    }

    #[test]
    fn the_refusal_names_the_lane_and_its_home() {
        let owned = OwnedTree { agent: "w", tree: "/t", pid: 7, lane: "", home: "/h", footer: "foot" };
        let message = broker_owned_message(&owned);
        assert!(message.starts_with("BLOCKED: a broker daemon owns this working tree (pid 7, root lane, /h).\n  agent: w   tree: /t\n"));
        assert!(message.ends_with("\n\nfoot"));
    }
}
