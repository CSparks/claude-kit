//! The name a project is called to the maintainer, never its letter code (hooks/lib/project-name.mjs).

use kit_store::registry::Registry;

/// One project to name. `root` is "" when it has none.
#[derive(Clone, Copy, Debug)]
pub struct Project<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub root: &'a str,
    pub ai_dir: &'a str,
}

/// The folder name made readable.
pub fn readable_name(_folder: &str) -> String {
    todo!()
}

/// The nearest folder name on `path` that is not generic ("src", "app", ...). `path` is absolute.
pub fn meaningful_folder(_path: &str) -> String {
    todo!()
}

/// The folder name a session in `cwd` is filed under: the registered project that holds it, else `meaningful_folder`.
pub fn project_name_for(_cwd: &str, _registry: &Registry) -> String {
    todo!()
}

pub fn proper_name(_project: &Project) -> String {
    todo!()
}

/// `(key, proper name)` in the order given, two projects of one name told apart by their parent folder.
pub fn proper_names(_projects: &[Project]) -> Vec<(String, String)> {
    todo!()
}
