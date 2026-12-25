//! A superproject push publishes no pointer to a submodule commit its remote lacks (hooks/lib/push-pins.mjs). A
//! pointer is pushed when a remote-tracking branch of the checked-out submodule contains the commit HEAD records.

use kit_base::exec::git_try;
use kit_base::jspath::{join, Style};
use kit_base::{jstext, Env};

use crate::gitlinks::{gitlink_paths, tree_pin, worktree_pin};
use crate::pattern::slashed;

const SHORT: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub path: String,
    pub sha: String,
}

/// True when a remote-tracking branch of the submodule at `path` contains `sha`.
pub fn pin_published(top: &str, path: &str, sha: &str, env: &Env) -> bool {
    let found = git_try(&["branch", "-r", "--contains", sha], &join(Style::native(), &[top, path]), env);
    found.ok && !jstext::trim(&found.out).is_empty()
}

/// The gitlinks of HEAD whose commit no remote-tracking branch of the submodule contains; a submodule that is not
/// checked out, or has no remote, cannot be judged and is skipped.
pub fn unpushed_pins(top: &str, env: &Env) -> Vec<Pin> {
    unpushed_pins_in(top, &gitlink_paths(top, env), env)
}

/// [`unpushed_pins`] for a caller that has listed the gitlinks already.
pub fn unpushed_pins_in(top: &str, paths: &[String], env: &Env) -> Vec<Pin> {
    let mut out = Vec::new();
    for path in paths.iter().cloned() {
        let sha = tree_pin(top, "HEAD", &path, env);
        if sha.is_empty() || worktree_pin(top, &path, env).is_empty() {
            continue;
        }
        // The JavaScript reads git's error text as a remote list too, and goes on to judge the pin.
        let remotes = git_try(&["remote"], &join(Style::native(), &[top, &path]), env);
        if jstext::trim(&remotes.out).is_empty() || pin_published(top, &path, &sha, env) {
            continue;
        }
        out.push(Pin { path, sha });
    }
    out
}

/// The block message, naming the submodule push to do first.
pub fn unpushed_pin_message(top: &str, pins: &[Pin], footer: &str) -> String {
    let short = |sha: &str| sha.get(..SHORT).unwrap_or(sha).to_string();
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: this push publishes {} submodule pointer(s) to a commit the submodule's remote does not have (KIT-T1363).", pins.len()),
        String::new(),
    ];
    lines.extend(pins.iter().map(|p| {
        format!("  {} -> {} ({}): on no remote-tracking branch of {}", p.path, short(&p.sha), p.sha, p.path)
    }));
    lines.push(String::new());
    lines.push("A clone of this push could not check the submodule out. Push the submodule first, then this:".to_string());
    lines.extend(pins.iter().map(|p| {
        let dir = slashed(&join(Style::native(), &[top, &p.path]));
        format!("  git -C \"{dir}\" push origin <the branch that holds {}>", short(&p.sha))
    }));
    lines.push("If it was pushed from another checkout, fetch in the submodule so its remote-tracking branches show it.".to_string());
    lines.push(String::new());
    lines.push(footer.to_string());
    lines.join("\n")
}
