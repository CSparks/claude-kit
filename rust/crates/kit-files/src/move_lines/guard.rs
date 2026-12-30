//! Which files `move-lines` may take lines from and write them into. Every file is, by its real path, a hand-written source
//! file of the checkout, behind no link and no hook, config or settings file. The source is one git tracks or one an Edit
//! or Write tool left as it is, so only lines that passed a check or a commit move.

use std::path::Path;

use kit_base::exec::git_try;
use kit_base::jspath::{self, slashed, Style};
use kit_base::{local_files, paths, Env};
use kit_shell::source_path::is_source_path;
use kit_store::history_blobs::{blob_id, endings};
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::tool_writes::{hash_of, record_tool_write, tool_write_proves};
use kit_store::turn_state::TurnStore;

use crate::on_disk::{is_inside, link_on_the_way, relative};

/// The writer the ledger names for a file this command wrote.
const WRITER: &str = "move-lines|";
const PROTECTED_FOLDERS: [&str; 5] = [".claude", ".claude-plugin", ".githooks", ".husky", ".ai"];
const KIT_HOOKS: &str = "hooks/";
/// Of the endings of a text: as it is, and with LF.
const AS_GIT_KEEPS_THEM: usize = 2;

pub struct Guard<'a> {
    /// The real path of the checkout's top.
    pub root: String,
    env: &'a Env,
    /// The hooks of the kit that runs.
    own_hooks: Option<String>,
    turns: TurnStore,
}

impl<'a> Guard<'a> {
    pub fn new(cwd: &str, kit_root: &str, env: &'a Env) -> Result<Guard<'a>, String> {
        let root = jspath::realpath(&paths::git_root(cwd, env)).ok_or_else(|| format!("{cwd} is not inside a git repository"))?;
        let own_hooks = jspath::realpath(&jspath::join(Style::native(), &[kit_root, "hooks"]));
        Ok(Guard { root, env, own_hooks, turns: TurnStore::of(env) })
    }

    fn below(&self, real: &str) -> String {
        slashed(&relative(&self.root, real))
    }

    fn is_protected(&self, rel: &str, real: &str) -> bool {
        let folder = rel.split_once('/').map_or("", |(folder, _)| folder);
        PROTECTED_FOLDERS.iter().any(|protected| folder.eq_ignore_ascii_case(protected))
            || rel.starts_with(KIT_HOOKS) && is_kit_checkout(Path::new(&self.root))
            || self.own_hooks.as_deref().is_some_and(|hooks| is_inside(hooks, real))
    }

    fn may_write(&self, path: &str) -> Result<(), String> {
        let real = jspath::nearest_real(path);
        if !is_inside(&self.root, &real) {
            return Err(format!("{path} is outside the git root {}", self.root));
        }
        let rel = self.below(&real);
        if !is_source_path(&rel, self.env) {
            return Err(format!("{path} is not a hand-authored source path (a source extension outside build output, .git and temp)"));
        }
        if let Some(link) = link_on_the_way(path, &self.root) {
            return Err(format!("{link} is a symlink: name the real file"));
        }
        if self.is_protected(&rel, &real) {
            return Err(format!("{path} is a hook, config or settings file of the kit or the project: change it with Edit or Write"));
        }
        Ok(())
    }

    fn is_saved(&self, rel: &str, bytes: &[u8]) -> bool {
        tool_write_proves(&self.turns, &self.root, rel, 0, &[hash_of(bytes)], "", false)
    }

    /// Whether these bytes of a file are what HEAD holds of it or what a tool saved: nobody wrote in it by hand since.
    pub fn is_accounted_for(&self, path: &str, bytes: &[u8]) -> bool {
        let Some(real) = jspath::realpath(path) else { return false };
        let rel = self.below(&real);
        let head = git_try(&["rev-parse", "--verify", "--quiet", &format!("HEAD:{rel}")], &self.root, self.env);
        let is_head = || endings(bytes.to_vec()).iter().take(AS_GIT_KEEPS_THEM).any(|bytes| blob_id(bytes) == head.out.trim());
        head.ok && is_head() || self.is_saved(&rel, bytes)
    }

    fn may_read(&self, source: &str) -> Result<(), String> {
        let real = jspath::realpath(source).ok_or_else(|| format!("{source} does not exist"))?;
        let rel = self.below(&real);
        let is_tracked = git_try(&["--literal-pathspecs", "ls-files", "--error-unmatch", "--", &rel], &self.root, self.env).ok;
        if is_tracked || local_files::read(&real).is_ok_and(|bytes| self.is_saved(&rel, &bytes)) {
            return Ok(());
        }
        Err(format!("{source} is neither tracked by git nor a file an Edit or Write tool left as it is: commit it, or save it with Write first"))
    }

    /// The first reason why the lines may not move.
    pub fn judge<'p>(&self, source: &'p str, dests: impl Iterator<Item = &'p str>) -> Result<(), String> {
        std::iter::once(source).chain(dests).try_for_each(|path| self.may_write(path))?;
        self.may_read(source)
    }

    /// Records what the finished move left in its files, so nobody takes them for written by hand.
    pub fn credit<'p>(&self, files: impl Iterator<Item = &'p str>, now_ms: i64) {
        for real in files.filter_map(jspath::realpath) {
            if let Ok(bytes) = local_files::read(&real) {
                record_tool_write(&self.turns, &self.root, &self.below(&real), &hash_of(&bytes), now_ms, WRITER, false);
            }
        }
    }
}
