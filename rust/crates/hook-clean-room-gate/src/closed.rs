//! Is a path in `closed_paths`? The lists of the path's own checkout and of the checkout the call stands in both apply,
//! as `scripts/q-closed.mjs` applies them.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_store::config::closed_paths;
use kit_store::exclusions::glob_to_regexp;

pub struct Closed<'a> {
    call: &'a Call,
}

/// The path with its existing part resolved (links, 8.3 names), forward-slashed, case-folded where the disk ignores case.
fn canonical(path: &str) -> String {
    let mut at = std::path::PathBuf::from(path);
    let mut tail = Vec::new();
    let real = loop {
        if let Ok(real) = std::fs::canonicalize(&at) {
            break real;
        }
        let Some(name) = at.file_name().map(ToOwned::to_owned) else { break at };
        tail.push(name);
        if !at.pop() {
            break at;
        }
    };
    let full = tail.iter().rev().fold(real, |path, name| path.join(name));
    let text = full.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).trim_end_matches('/');
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
}

/// An entry closes the path it names and everything under it.
fn closes(entry: &str, path: &str) -> bool {
    let glob = entry.contains(['*', '?']).then(|| glob_to_regexp(entry.trim_start_matches('/'))).flatten();
    let mut at = path;
    while !at.is_empty() {
        // glob_to_regexp drops a pattern's leading slash, so the path is matched without its own.
        if glob.as_ref().map_or(at == entry, |glob| glob.is_match(at.trim_start_matches('/'))) {
            return true;
        }
        at = &at[..at.rfind('/').unwrap_or(0)];
    }
    false
}

impl<'a> Closed<'a> {
    pub fn new(call: &'a Call) -> Closed<'a> {
        Closed { call }
    }

    pub fn holds(&self, path: &str) -> bool {
        let full = canonical(path);
        let own = paths::git_root_of_file(path, &self.call.env);
        [self.call.root(), own].iter().filter(|root| !root.is_empty()).any(|root| {
            closed_paths(root).iter().any(|entry| {
                let base = canonical(root);
                closes(&canonical(&jspath::resolve(Style::native(), &base, &[entry])), &full)
            })
        })
    }
}
