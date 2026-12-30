//! What one call knows of its surroundings.

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_base::{local_files, Env};
use kit_store::frameworks::frameworks::frameworks_for;
use kit_store::registry::{read_registry, registry_path, Registry};

pub struct Ctx {
    pub env: Env,
    /// The folder the command was run in.
    pub cwd: String,
    /// The kit folder this program belongs to; its `frameworks/` says which submodules are frameworks.
    pub kit_root: String,
    pub registry: Registry,
    pub registry_file: String,
}

/// A framework submodule a repo declares.
pub struct FrameworkRoot {
    pub name: String,
    /// The submodule's path in the repo.
    pub path: String,
    pub dir: String,
}

pub fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

pub fn is_absolute(path: &str) -> bool {
    let drive = matches!(path.as_bytes(), [letter, b':', b'/', ..] if letter.is_ascii_alphabetic());
    drive || jspath::is_absolute(Style::native(), path)
}

/// `path` relative to `root`, forward-slashed.
pub fn relative(root: &str, path: &str) -> String {
    jspath::slashed(&jspath::relative(Style::native(), root, path))
}

pub fn exists(path: &str) -> bool {
    local_files::exists(path)
}

impl Ctx {
    pub fn new(env: Env, cwd: String, kit_root: String) -> Ctx {
        let registry_file = registry_path(&env);
        Ctx { registry: read_registry(&registry_file), registry_file, env, cwd, kit_root }
    }

    /// `path.resolve(base, path)`.
    pub fn resolve_in(&self, base: &str, path: &str) -> String {
        jspath::resolve(Style::native(), &self.cwd, &[base, path])
    }

    pub fn resolve(&self, path: &str) -> String {
        jspath::resolve(Style::native(), &self.cwd, &[path])
    }

    /// `path`, a name the command line gives, from the folder `base`; an empty one is `base` itself. What it gives is the
    /// text to open, never `path`. The error says why nothing is opened.
    pub fn local(&self, base: &str, path: &str) -> Result<LocalPath, String> {
        let named = if path.is_empty() { "." } else { path };
        LocalPath::of(base, &self.cwd).and_then(|base| base.join(named)).ok_or_else(|| format!("'{path}' is not on a local drive, and q opens nothing else"))
    }

    /// The framework submodules `root` declares, checked out or not.
    pub fn frameworks(&self, root: &str) -> Vec<FrameworkRoot> {
        frameworks_for(root, &join(&[&self.kit_root, "frameworks"]))
            .into_iter()
            .filter_map(|framework| {
                let path = framework.submodule.filter(|path| !path.is_empty())?;
                let name = framework.name.filter(|name| !name.is_empty()).unwrap_or_else(|| path.clone());
                Some(FrameworkRoot { name, dir: join(&[root, &path]), path })
            })
            .collect()
    }
}
