//! The file that holds a work item, looked for in every store it can be in (`findItemFile`, scripts/q-show.mjs).

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_runtime;
use kit_base::{local_files, Env};

use super::id_utils::read_id_config;
use crate::frameworks::cap_routing::{project_table, Project};
use crate::frameworks::frameworks::frameworks_for;
use crate::registry::Registry;

const STORES: [&str; 7] = ["tickets", "tickets/archive", "decisions", "notes", "questions", "inbox", "epics"];
/// The scope of a store that names no id key.
const NO_KEY: &str = "X";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// Does `name` hold `id`: by the id it starts with, or by the id a file without one is listed under
/// (`<KEY>-<STORE>-<file name>`), whole or up to a dash.
fn holds(name: &str, id: &str, listed_as: &str) -> bool {
    let Some(stem) = name.strip_suffix(".md") else { return false };
    let starts = |text: &str| text == id || text.strip_prefix(id).is_some_and(|rest| rest.starts_with('-'));
    starts(stem) || name == id || name.strip_prefix(id).is_some_and(|rest| rest.starts_with('-')) || starts(&format!("{listed_as}{stem}"))
}

/// The file of `id` in one store folder.
pub fn find_in(ai_dir: &str, id: &str) -> Option<String> {
    let key = Some(read_id_config(Path::new(ai_dir)).key).filter(|key| !key.is_empty()).unwrap_or_else(|| NO_KEY.to_string());
    STORES.iter().find_map(|store| {
        let folder = store.split('/').next().unwrap_or(store).to_uppercase();
        let listed_as = format!("{key}-{folder}-");
        let names = local_files::entries(&join(&[ai_dir, store])).ok()?.map(|entry| entry.file_name().to_string_lossy().into_owned());
        names.into_iter().find(|name| holds(name, id, &listed_as)).map(|name| join(&[ai_dir, store, &name]))
    })
}

/// Who asks.
pub struct Asker<'a> {
    pub env: &'a Env,
    pub cwd: &'a str,
    pub kit_root: &'a str,
    pub registry: &'a Registry,
}

impl Asker<'_> {
    /// The registered stores in the order they are asked. A store in the temp folder is a test's copy: it answers last.
    fn registered(&self) -> Vec<String> {
        let kit = jspath::realpath(self.kit_root).unwrap_or_else(|| self.kit_root.to_string());
        let own = (!is_sealed_runtime(&kit, self.cwd, self.env)).then(|| join(&[self.kit_root, ".ai"]));
        let real = |path: &str| jspath::realpath(path).unwrap_or_else(|| jspath::resolve(Style::native(), self.cwd, &[path])).to_lowercase();
        let temp = real(&self.env.temp_dir());
        let (copies, stores): (Vec<String>, Vec<String>) =
            own.into_iter().chain(project_table(self.registry).into_iter().map(|Project { ai_dir, .. }| ai_dir)).partition(|dir| real(dir).starts_with(&temp));
        stores.into_iter().chain(copies).collect()
    }

    /// The file of `id`: in the store of `root`, in its frameworks' stores, then in every registered project's.
    pub fn find(&self, id: &str, root: &str) -> Option<String> {
        let submodules = frameworks_for(root, &join(&[self.kit_root, "frameworks"])).into_iter().filter_map(|framework| framework.submodule);
        // A framework's store without an id key is no store of its own: its items are in the registered one.
        let frameworks = submodules
            .filter(|path| !path.is_empty())
            .map(|path| join(&[root, &path, ".ai"]))
            .filter(|dir| !read_id_config(Path::new(dir)).key.is_empty());
        let mut near = std::iter::once(join(&[root, ".ai"])).chain(frameworks).filter(|dir| local_files::exists(dir));
        near.find_map(|dir| find_in(&dir, id)).or_else(|| self.registered().iter().find_map(|dir| find_in(dir, id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_names_its_file_whole_or_up_to_a_dash() {
        let holds = |name: &str, id: &str| holds(name, id, "KIT-INBOX-");
        assert!(holds("KIT-T12.md", "KIT-T12") && holds("KIT-T12-a-title.md", "KIT-T12"));
        assert!(holds("2026-01-02-1530-x.md", "KIT-INBOX-2026-01-02-1530") && holds("2026-01-02.md", "KIT-INBOX-2026-01-02"));
        assert!(!holds("KIT-T123.md", "KIT-T12") && !holds("KIT-T12-a.txt", "KIT-T12") && !holds("KIT-T12.md", "KIT-INBOX-KIT-T1"));
    }
}
