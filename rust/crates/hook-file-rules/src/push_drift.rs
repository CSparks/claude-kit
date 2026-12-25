//! A superproject push is refused while a checked-out submodule is not at the commit HEAD records
//! (hooks/lib/push-drift.mjs, KIT-T1447). Order to follow: the submodule first, then the pin commit, then the push.

use kit_base::exec::git_try;
use kit_base::jspath::{join, Style};
use kit_base::{jstext, Env};

use crate::gitlinks::{tree_pin_by, worktree_pin_by, Ask};
use crate::pattern::slashed;

const SHORT: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drift {
    pub path: String,
    pub recorded: String,
    pub current: String,
    pub branch: String,
    pub on_remote: bool,
    pub behind: bool,
}

/// One per gitlink of `paths` that is checked out, has a remote and whose HEAD is not the commit HEAD of `top` records.
/// The pointers and remotes are read by the caller's `ask`, which keeps that a read failed.
pub fn submodule_drift(top: &str, paths: &[String], ask: Ask, env: &Env) -> Vec<Drift> {
    paths
        .iter()
        .filter_map(|path| {
            let recorded = tree_pin_by(top, "HEAD", path, ask);
            let current = worktree_pin_by(top, path, ask);
            let dir = join(Style::native(), &[top, path]);
            if recorded.is_empty() || current.is_empty() || recorded == current {
                return None;
            }
            if jstext::trim(&ask(&dir, &["remote"])).is_empty() {
                return None;
            }
            let found = git_try(&["branch", "-r", "--contains", &current], &dir, env);
            let behind = git_try(&["merge-base", "--is-ancestor", &current, &recorded], &dir, env).ok;
            let branch = jstext::trim(&git_try(&["branch", "--show-current"], &dir, env).out).to_string();
            let on_remote = found.ok && !jstext::trim(&found.out).is_empty();
            Some(Drift { path: path.clone(), recorded, current, branch, on_remote, behind })
        })
        .collect()
}

fn short(sha: &str) -> &str {
    sha.get(..SHORT).unwrap_or(sha)
}

fn state(d: &Drift) -> &'static str {
    match (d.behind, d.on_remote) {
        (true, _) => "checked out BEHIND the recorded commit",
        (false, true) => "checked out at a pushed commit the pointer does not name",
        (false, false) => "checked out at a commit on no remote-tracking branch (unpushed work)",
    }
}

fn steps(top: &str, d: &Drift) -> Vec<String> {
    let top_slashed = slashed(top);
    let sub = slashed(&join(Style::native(), &[top, &d.path]));
    let (path, sha) = (&d.path, short(&d.current));
    if d.behind {
        return vec![
            format!("  - restore the recorded state: git -C \"{top_slashed}\" submodule update -- {path}"),
            format!("    (or, if the older checkout is intended, commit the pin to {sha} as in step 2 below)"),
        ];
    }
    let mut out = Vec::new();
    if !d.on_remote {
        let branch = if d.branch.is_empty() { "<branch>" } else { &d.branch };
        out.push(format!("  1. push the submodule first, the exact commit: git -C \"{sub}\" push origin {}:{branch}   ({sha})", d.current));
    }
    let step = if d.on_remote { "1" } else { "2" };
    out.push(format!(
        "  {step}. commit the pin: git -C \"{top_slashed}\" add -- {path} && git -C \"{top_slashed}\" commit -m \"Pin {path} to {sha}: <ticket>\" -- {path}"
    ));
    out
}

/// The block message, naming the exact steps in order.
pub fn drift_message(top: &str, drifts: &[Drift], footer: &str) -> String {
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: this push leaves {} submodule pointer(s) out of step with their checkouts (KIT-T1447).", drifts.len()),
        String::new(),
    ];
    lines.extend(drifts.iter().map(|d| {
        format!("  {}: HEAD records {} ({}), {} {} ({})", d.path, short(&d.recorded), d.recorded, state(d), short(&d.current), d.current)
    }));
    lines.push(String::new());
    lines.push("Code pushed now was written against the checkout, not the recorded pointer; a clean clone cannot build it. In this order:".to_string());
    lines.extend(drifts.iter().flat_map(|d| steps(top, d)));
    lines.push("  then push this repo again.".to_string());
    lines.push(String::new());
    lines.push(footer.to_string());
    lines.join("\n")
}
