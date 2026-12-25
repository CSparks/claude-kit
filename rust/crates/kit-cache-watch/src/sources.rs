//! The store folders being watched, and what a changed path under them means.

use std::collections::HashSet;
use std::path::Path;
use std::time::UNIX_EPOCH;

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_runtime;
use kit_base::Env;
use kit_store::cache;
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::tickets::id_utils::{is_item_path, read_id_config};

use super::FAILED_MARK;

struct Source {
    /// As the registry names it, which is what the hydrate takes.
    dir: String,
    /// Where it really is (a repo's `.ai` is often a junction into the data repo), with `/`, folded on Windows.
    real: String,
    scope: String,
}

#[derive(Default)]
pub struct Sources {
    list: Vec<Source>,
    pub watched: HashSet<(String, bool)>,
}

#[derive(Debug, PartialEq)]
pub enum Seen {
    Item(String),
    Everything,
    Registry,
    /// Some process's sync failed and left its mark.
    Failed,
    Nothing,
}

fn comparable(path: &str) -> String {
    let path = path.trim_start_matches(r"\\?\").replace('\\', "/");
    match cfg!(windows) {
        true => path.to_lowercase(),
        false => path,
    }
}

/// `statSync`'s `mtimeMs` and size, None for no file.
fn stat(path: &str) -> Option<(f64, u64)> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let nanos = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some(((nanos / 1_000_000_000) as f64 * 1e3 + (nanos % 1_000_000_000) as f64 / 1e6, meta.len()))
}

impl Sources {
    /// Reads the registry again and returns the real folders of the stores.
    pub fn load(&mut self, env: &Env, kit_root: &str) -> Vec<String> {
        let kit = (!is_sealed_runtime(kit_root, kit_root, env)).then(|| jspath::join(Style::native(), &[kit_root, ".ai"]));
        let registry = read_registry(&registry_path(env));
        let dirs = kit.into_iter().chain(project_ai_dirs(&registry).into_iter().map(|(_, dir)| dir));
        let known: HashSet<String> = self.list.iter().map(|s| s.real.clone()).collect();
        let (mut list, mut added) = (Vec::new(), Vec::new());
        for dir in dirs {
            let Some(real) = jspath::realpath(&dir) else { continue };
            let key = comparable(&real);
            if list.iter().any(|s: &Source| s.real == key) {
                continue;
            }
            if !known.contains(&key) {
                added.push(real);
            }
            let scope = read_id_config(Path::new(&dir)).key;
            list.push(Source { dir, real: key, scope });
        }
        self.list = list;
        added
    }

    pub fn classify(&self, env: &Env, path: &str, appeared: bool) -> Seen {
        let folded = comparable(path);
        let db = comparable(&cache::db_path(env));
        let real_db = jspath::realpath(&cache::db_path(env)).map(|p| comparable(&p));
        if folded == db || Some(&folded) == real_db.as_ref() {
            return if appeared { Seen::Everything } else { Seen::Nothing };
        }
        if folded.ends_with(&format!("/{FAILED_MARK}")) {
            return if Path::new(path).exists() { Seen::Failed } else { Seen::Nothing };
        }
        if folded.rsplit('/').next() == comparable(&registry_path(env)).rsplit('/').next() {
            return Seen::Registry;
        }
        let under = |s: &Source| folded.strip_prefix(&s.real).and_then(|rest| rest.strip_prefix('/')).map(str::len);
        let Some((source, length)) = self.list.iter().find_map(|s| under(s).map(|length| (s, length))) else { return Seen::Nothing };
        // The same tail of the path as given, so the file keeps its own letter case.
        let given = path.replace('\\', "/");
        let relpath = given.get(given.len().saturating_sub(length)..).unwrap_or_default();
        if relpath == "config.yml" {
            return Seen::Everything;
        }
        if !is_item_path(relpath) {
            // A store folder that arrived or left whole brings or takes files no notice names.
            let folder = !relpath.contains('.') && !relpath.contains('/') && (appeared || !Path::new(path).exists());
            return if folder { Seen::Everything } else { Seen::Nothing };
        }
        let file = jspath::join(Style::native(), &[&source.dir, relpath]);
        match cache::unchanged(env, &source.scope, relpath, stat(&file)) {
            Ok(true) => Seen::Nothing,
            _ => Seen::Item(file),
        }
    }
}
