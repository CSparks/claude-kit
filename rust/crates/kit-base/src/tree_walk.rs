//! Every source-bearing folder of a repo with its direct files and folders, skipping build output, dot folders, links
//! and other repos.

use std::fs;
use std::path::Path;

use crate::jspath::{self, Style};
use crate::jstext;

pub const SKIP_DIRS: &[&str] =
    &["node_modules", "target", "dist", "build", "vendor", "coverage", "__pycache__", "out", "bin", "obj"];
pub const SOURCE_EXT: &[&str] = &[
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "rs", "py", "go", "java", "rb", "php", "cs", "swift", "kt", "c", "cc", "cpp", "cxx",
    "h", "hpp", "vue", "svelte", "sql", "wgsl", "glsl", "rhai",
];
pub const MANIFESTS: &[&str] = &["Cargo.toml", "package.json", "pyproject.toml", "go.mod", "pom.xml"];
const MAX_DEPTH: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirEntries {
    pub files: Vec<String>,
    pub dirs: Vec<String>,
}

pub fn ext_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()).unwrap_or_default()
}

pub fn is_source(name: &str) -> bool {
    SOURCE_EXT.contains(&ext_of(name).as_str())
}

fn visit(root: &str, legacy: &str, rel: &str, depth: usize, out: &mut Vec<(String, DirEntries)>) {
    let style = Style::native();
    let Ok(listing) = fs::read_dir(jspath::join(style, &[root, rel])) else { return };
    let mut found = DirEntries::default();
    for entry in listing.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_file() {
            found.files.push(name);
        } else if kind.is_dir() {
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let another_repo = Path::new(&jspath::join(style, &[root, &child, ".git"])).exists();
            if another_repo || child.to_lowercase() == legacy {
                continue;
            }
            found.dirs.push(name);
        }
    }
    found.files.sort_by(|a, b| jstext::cmp_utf16(a, b));
    found.dirs.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let dirs = found.dirs.clone();
    out.push((rel.to_string(), found));
    if depth < MAX_DEPTH {
        for dir in dirs {
            let child = if rel.is_empty() { dir } else { format!("{rel}/{dir}") };
            visit(root, legacy, &child, depth + 1, out);
        }
    }
}

/// The folders in visit order, keyed by slashed path relative to `root` ("" for the root). `legacy_dir` is the
/// project's configured frozen folder, "" when none.
pub fn walk_tree(root: &str, legacy_dir: &str) -> Vec<(String, DirEntries)> {
    let mut out = Vec::new();
    visit(root, &legacy_dir.to_lowercase(), "", 0, &mut out);
    out
}
