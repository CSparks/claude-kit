//! The files the graph covers: what git lists in the repo and in each framework submodule, or a walk where git does not
//! answer. Build output, vendored code and the folders of agents are left out, and the repo's retired code unless asked for.

use std::collections::HashSet;

use kit_base::local_path::LocalPath;
use kit_base::Env;
use kit_q::ctx::Ctx;
use kit_q::index::git::output_text;
use kit_q::index::source::{roots, Root};
use kit_store::config::legacy_dir;

use crate::crates::under;
use crate::extract::{extension, extensions};

const SKIPPED: [&str; 13] =
    ["node_modules", ".git", "target", "dist", "build", ".venv", "venv", "__pycache__", ".cache", "vendor", ".next", "coverage", ".claude"];
const PAGE: &str = ".html";

fn walk(dir: &LocalPath, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = dir.entries() else { return };
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = under(rel, &name);
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                if let Some(folder) = dir.join(&name).filter(|_| !SKIPPED.contains(&name.as_str())) {
                    walk(&folder, &child, out);
                }
            }
            Ok(_) => out.push(child),
            Err(_) => {}
        }
    }
}

/// The files of one tree, relative to it.
fn listed(dir: &LocalPath, env: &Env) -> Vec<String> {
    let told = output_text(dir.as_str(), &["ls-files", "-co", "--exclude-standard", "-z"], env).filter(|told| !told.is_empty());
    let mut files: Vec<String> = match told {
        Some(told) => told.split('\0').filter(|path| !path.is_empty()).map(str::to_string).collect(),
        None => {
            let mut out = Vec::new();
            walk(dir, "", &mut out);
            out
        }
    };
    files.retain(|path| !path.split('/').any(|part| SKIPPED.contains(&part)));
    files
}

pub struct Sources {
    /// Relative to the root, each once.
    pub code: Vec<String>,
    /// The web pages of the repo itself.
    pub pages: Vec<String>,
}

pub fn sources(ctx: &Ctx, root: &LocalPath, with_legacy: bool) -> Sources {
    let read: HashSet<&str> = extensions().collect();
    let legacy = if with_legacy { String::new() } else { legacy_dir(root.as_str()).to_lowercase() };
    let is_legacy = |path: &str| !legacy.is_empty() && path.to_lowercase().strip_prefix(&legacy).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let (mut code, mut pages, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    for Root { dir, prefix } in roots(ctx, root.as_str()) {
        let Some(dir) = LocalPath::full(&dir) else { continue };
        for path in listed(&dir, &ctx.env) {
            let extension = extension(&path);
            if prefix.is_empty() && extension == PAGE {
                pages.push(path);
            } else if read.contains(extension) {
                let path = format!("{prefix}{path}");
                if !is_legacy(&path) && seen.insert(path.clone()) {
                    code.push(path);
                }
            }
        }
    }
    Sources { code, pages }
}
