//! A project's committed memory (`.claude/memory`) and the harness's machine-local copy are one folder, by a link the
//! start makes when nothing would be lost (hooks/memory-link.mjs).

use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Already one folder, no committed memory, or no home folder to link from.
    None,
    Linked,
    /// Both hold their own memory: neither is touched.
    Diverged,
    Failed,
}

pub struct Memory {
    pub repo: String,
    pub harness: String,
}

pub fn memory_of(env: &Env, root: &str) -> Memory {
    let claude = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let encoded = root.replace([':', '\\', '/', ' '], "-");
    Memory { repo: join(&[root, ".claude", "memory"]), harness: join(&[&claude, "projects", &encoded, "memory"]) }
}

fn real(path: &str) -> Option<String> {
    jspath::realpath(path).map(|p| p.to_lowercase())
}

/// A directory of its own, not a link, that holds something.
fn holds_its_own(path: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some())
}

/// Removes a link, a file or an empty directory. A directory with anything in it stays.
fn clear(path: &str) {
    let Ok(found) = std::fs::symlink_metadata(path) else { return };
    // What stays in the way makes the link fail, which is reported.
    if found.is_dir() || found.file_type().is_symlink() {
        let _ = std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path));
    } else {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(windows)]
fn link(target: &str, at: &str) -> io::Result<()> {
    junction::create(target, at)
}

#[cfg(not(windows))]
fn link(target: &str, at: &str) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

pub fn unify(env: &Env, root: &str) -> Action {
    let Memory { repo, harness } = memory_of(env, root);
    if root.is_empty() || !Path::new(&harness).is_absolute() || !Path::new(&repo).exists() {
        return Action::None;
    }
    let (repo_real, harness_real) = (real(&repo), real(&harness));
    if repo_real.is_some() && repo_real == harness_real {
        return Action::None;
    }
    if holds_its_own(&harness) {
        return Action::Diverged;
    }
    let made = Path::new(&harness).parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
        clear(&harness);
        link(&repo, &harness)
    });
    if made.is_ok() {
        Action::Linked
    } else {
        Action::Failed
    }
}

/// The command that links the two by hand.
fn command(env: &Env, memory: &Memory) -> String {
    let Memory { repo, harness } = memory;
    if env.is_windows() {
        format!("(after backing up {harness}) Remove-Item -Recurse -Force \"{harness}\"; New-Item -ItemType Junction -Path \"{harness}\" -Target \"{repo}\"")
    } else {
        format!("(after backing up \"{harness}\") rm -rf \"{harness}\" && ln -s \"{repo}\" \"{harness}\"")
    }
}

/// Unifies, and the line that says what was done.
pub fn banner(env: &Env, root: &str) -> Option<String> {
    let action = unify(env, root);
    let memory = memory_of(env, root);
    let Memory { repo, harness } = &memory;
    match action {
        Action::None => None,
        Action::Linked => Some(format!("!! MEMORY LINK HEALED: {harness} → {repo} (harness memory was machine-local; now writes to the committed, synced copy).")),
        Action::Diverged => Some(format!(
            "!! MEMORY SPLIT: the harness wrote local memory at {harness} that DIFFERS from the committed {repo} — reconcile the two, then link: {}",
            command(env, &memory)
        )),
        Action::Failed => Some(format!(
            "!! MEMORY NOT UNIFIED: could not auto-link {harness} → {repo}; new memory may be machine-local + lost. Link it: {}",
            command(env, &memory)
        )),
    }
}
