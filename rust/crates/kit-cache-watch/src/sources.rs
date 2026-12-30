//! The store folders being watched, and what a changed path under them means.

use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_runtime;
use kit_base::Env;
use kit_store::cache::{self, fill::FAILED_MARK};
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::tickets::id_utils::{is_item_path, read_id_config};

use super::os::folder_id;

#[derive(Clone)]
struct Source {
    /// As the registry names it, which is what the hydrate takes.
    dir: String,
    /// Where it really is: a repo's `.ai` is often a junction into the data repo.
    folder: String,
    /// `folder` with `/`, folded on Windows.
    real: String,
    scope: String,
}

#[derive(Default)]
pub struct Sources {
    list: Vec<Source>,
}

/// The folders being watched, each with what it was when its watch began.
#[derive(Default)]
pub struct Folders {
    watched: HashMap<(String, bool), Option<(u64, u64)>>,
    missed: bool,
}

impl Folders {
    /// Has `watch` begin on each of `wanted` that is not the folder watched under that name. True when a recursive one, a
    /// store, is among them.
    pub fn renew(&mut self, wanted: Vec<(String, bool)>, watch: impl Fn(&str, bool) -> bool) -> bool {
        let mut is_new = false;
        self.missed = false;
        for (folder, recursive) in wanted {
            let id = folder_id(Path::new(&folder));
            let key = (folder, recursive);
            if id.is_some() && self.watched.get(&key) == Some(&id) {
                continue;
            }
            if id.is_some() && watch(&key.0, recursive) {
                is_new |= recursive;
                self.watched.insert(key, id);
            } else {
                self.missed = true;
                self.watched.remove(&key);
            }
        }
        is_new
    }

    /// Its watch ended, so the next [`Folders::renew`] begins another, also on the very same folder.
    pub fn forget(&mut self, folder: &str) {
        self.watched.retain(|(watched, _), _| watched != folder);
    }

    /// False when a folder could not be watched.
    pub fn is_complete(&self) -> bool {
        !self.missed
    }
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

/// `statSync`'s `mtimeMs` and size.
pub type Stat = (f64, u64);

/// `None` for anything but a file.
pub fn time_and_size(meta: &std::fs::Metadata) -> Option<Stat> {
    let nanos = meta.is_file().then(|| meta.modified().ok()).flatten()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some(((nanos / 1_000_000_000) as f64 * 1e3 + (nanos % 1_000_000_000) as f64 / 1e6, meta.len()))
}

pub fn stat(path: &str) -> Option<Stat> {
    time_and_size(&std::fs::metadata(path).ok()?)
}

impl Sources {
    /// The stores the registry names now, or those of `last` while it cannot be read. A store whose folder is away for a
    /// moment stays on the list.
    pub fn load(env: &Env, kit_root: &str, last: &Sources) -> Sources {
        let registry = read_registry(&registry_path(env));
        if registry.unreadable && !last.list.is_empty() {
            return Sources { list: last.list.clone() };
        }
        let kit = (!is_sealed_runtime(kit_root, kit_root, env)).then(|| jspath::join(Style::native(), &[kit_root, ".ai"]));
        let mut list: Vec<Source> = Vec::new();
        for dir in kit.into_iter().chain(project_ai_dirs(&registry).into_iter().map(|(_, dir)| dir)) {
            let source = match jspath::realpath(&dir) {
                Some(real) => Source { real: comparable(&real), scope: read_id_config(Path::new(&dir)).key, folder: real, dir },
                None => match last.list.iter().find(|known| known.dir == dir) {
                    Some(known) => known.clone(),
                    None => continue,
                },
            };
            if list.iter().all(|known| known.real != source.real) {
                list.push(source);
            }
        }
        Sources { list }
    }

    /// Each store's folder, as the hydrate takes it, and its project.
    pub fn stores(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.list.iter().map(|source| (source.dir.as_str(), source.scope.as_str()))
    }

    /// The real folders of the stores.
    pub fn folders(&self) -> impl Iterator<Item = String> + '_ {
        self.list.iter().map(|source| source.folder.clone())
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
            // A folder that arrived or left whole brings or takes files no notice names.
            let holds_items = !relpath.contains('.') && (!relpath.contains('/') || relpath == "tickets/archive");
            let folder = holds_items && (appeared || !Path::new(path).exists());
            return if folder { Seen::Everything } else { Seen::Nothing };
        }
        let file = jspath::join(Style::native(), &[&source.dir, relpath]);
        match cache::unchanged(env, &source.scope, relpath, stat(&file)) {
            // An older kit version may have read the file, without its frontmatter.
            Ok(true) if cache::front_held(env, &source.scope, relpath) == Ok(true) => Seen::Nothing,
            _ => Seen::Item(file),
        }
    }
}
