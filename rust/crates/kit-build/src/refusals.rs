//! A cargo build writes only into a target folder of its own source tree (scripts/broker/target-owner.mjs), and a manifest
//! path into a workspace whose settings cargo will not load is warned about (scripts/broker/manifest-config.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::slots::cargo_metadata_read::workspace_args;
use regex::Regex;

use crate::command::{config_files, folders_above};

static WORKSPACE_TABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*\[workspace\]").expect("fixed pattern"));
const GIT_FOLDER: &str = "/.git/";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn marks_root(dir: &str) -> bool {
    let has = |name: &str| Path::new(&join(&[dir, name])).exists();
    has("Cargo.lock") || has(".git") || std::fs::read_to_string(join(&[dir, "Cargo.toml"])).is_ok_and(|text| WORKSPACE_TABLE.is_match(&text))
}

/// The nearest folder at or above `path` that holds a lock file, a repository or a workspace, as its real path.
pub fn source_root(path: &str) -> Option<String> {
    let root = folders_above(path).into_iter().find(|dir| marks_root(dir))?;
    Some(jspath::realpath(&root).unwrap_or(root))
}

pub fn comparable(path: &str) -> String {
    let slashed = path.replace('\\', "/").trim_end_matches('/').to_string();
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

/// Whether `root` is an export of the checkout `other` lies in, kept under that checkout's own `.git`.
fn is_export_of(root: &str, other: &str) -> bool {
    let root = comparable(root);
    root.find(GIT_FOLDER).is_some_and(|at| comparable(other).starts_with(&format!("{}/", &root[..at])))
}

/// The refusal of a build whose target folder belongs to another source tree. `target_dir` is empty when none is named.
pub fn foreign_target(target_dir: &str, args: &[String], cwd: &str) -> Option<String> {
    if target_dir.is_empty() {
        return None;
    }
    let at = workspace_args(args, cwd);
    let sources = if at.manifest.is_empty() { at.cwd } else { jspath::dirname(Style::native(), &at.manifest) };
    let (target_root, own_root) = (source_root(target_dir)?, source_root(&sources)?);
    if comparable(&target_root) == comparable(&own_root) || is_export_of(&own_root, &target_root) || is_export_of(&target_root, &own_root) {
        return None;
    }
    Some(
        [
            format!("[build-budget] refused: the target folder {target_dir} belongs to another source tree ({target_root}), not the one this build runs in ({own_root})."),
            "Cargo keys a local crate by its workspace-relative path, so this build would overwrite that tree's artifacts and the next build there would link stale ones.".to_string(),
            "Give this build its own target folder: one beneath its own tree, or one outside every source tree (a baseline build of an export uses its own).".to_string(),
        ]
        .join("\n"),
    )
}

pub fn cargo_home(env: &Env) -> String {
    env.non_empty("CARGO_HOME").map_or_else(|| join(&[&env.home_dir(), ".cargo"]), str::to_string)
}

/// One line for each `.cargo` folder above the named manifest that cargo will not load from `cwd`.
pub fn unloaded_config_warnings(args: &[String], cwd: &str, env: &Env) -> Vec<String> {
    let manifest = workspace_args(args, cwd).manifest;
    if manifest.is_empty() {
        return Vec::new();
    }
    let loaded: Vec<String> = folders_above(cwd).iter().map(|dir| comparable(dir)).collect();
    let home = comparable(&jspath::resolve(Style::native(), cwd, &[&cargo_home(env)]));
    let folders = folders_above(&jspath::dirname(Style::native(), &manifest)).into_iter().filter(|dir| !loaded.contains(&comparable(dir)));
    folders
        .map(|workspace| (join(&[&workspace, ".cargo"]), workspace))
        .filter(|(settings, _)| comparable(settings) != home && config_files(settings).iter().any(|file| Path::new(file).exists()))
        .map(|(settings, workspace)| {
            format!("[build-budget] --manifest-path reaches into {workspace}, whose {settings} cargo will not load from {cwd} (it reads .cargo from the working directory and its parents): the run loses that config's linker and jobs, and its changed config value marks every crate dirty each time the command switches between the two directories. Run it from that workspace: cd {workspace} && cargo ...")
        })
        .collect()
}
