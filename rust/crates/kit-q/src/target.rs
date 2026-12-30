//! Which tree a search answers from (scripts/q-code-target.mjs, scripts/q-dir-target.mjs): the caller's repo, a registered
//! project, the checkout another folder lies in, or that folder read off the disk.

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;

use crate::ctx::{dirname, is_absolute, relative, Ctx};
use crate::flags::Flags;
use crate::index::git::run;
use crate::index::Source;
use crate::row::Row;
use crate::scan_dir::{scan, Scan};
use crate::{project, Stop};

const GIT_LIMIT_MS: u64 = 10_000;

pub struct Target {
    pub root: String,
    pub source: Source,
    /// The scan that answers, and the folder as it was named.
    pub scanned: Option<(Scan, String)>,
    /// Put before every place of an answer from another checkout.
    pub prefix: Option<String>,
    /// The `--path` filter, relative to `root`.
    pub path: Option<String>,
}

/// Why there is nothing to search.
pub enum Lost {
    Note(Row),
    Stop(Stop),
}

impl From<Stop> for Lost {
    fn from(stop: Stop) -> Lost {
        Lost::Stop(stop)
    }
}

/// An absolute path inside `root` as one relative to it; any other path as it is.
pub fn repo_relative(root: &str, path: &str) -> String {
    if !is_absolute(path) {
        return path.to_string();
    }
    let rel = relative(root, path);
    if rel.starts_with("..") || jspath::is_absolute(Style::native(), &rel) { path.to_string() } else { rel }
}

/// The checkout that indexes `dir`, and `dir` relative to its top. `None` for a folder in no work tree and an ignored one.
fn indexed_place(ctx: &Ctx, dir: &LocalPath) -> Option<(String, String)> {
    let path = dir.as_str().to_string();
    let cwd = if dir.metadata().ok()?.is_dir() { path.clone() } else { dirname(&path) };
    let ask = |args: &[&str]| run(&cwd, args, None, Some(GIT_LIMIT_MS), &ctx.env);
    let top = ask(&["rev-parse", "--show-toplevel"]);
    let top_dir = String::from_utf8_lossy(&top.stdout).trim().to_string();
    if !top.succeeded() || top_dir.is_empty() || ask(&["check-ignore", "-q", "--", &path]).succeeded() {
        return None;
    }
    let root = ctx.resolve(&top_dir);
    let rel = relative(&root, &path);
    (!rel.starts_with("..")).then(|| (jspath::slashed(&root), rel))
}

fn in_project(ctx: &Ctx, name: &str, path: Option<String>) -> Result<Target, Lost> {
    let root = project::checkout(ctx, name)?;
    Ok(Target { path: path.map(|path| repo_relative(&root, &path)), root, source: Source::Repo, scanned: None, prefix: None })
}

pub fn resolve(ctx: &Ctx, flags: &Flags, root: &str, source: &Source) -> Result<Target, Lost> {
    let mut path = flags.one_path().map(str::to_string);
    let mut dir = flags.dir.clone();
    let mut named = flags.project.clone();
    if let Some(repo) = &flags.repo {
        if project::is_known(ctx, repo) {
            named = Some(repo.clone());
        } else if ctx.local(".", repo).map_err(Stop::Message)?.exists() {
            dir = Some(repo.clone());
        } else {
            return Err(Lost::Note(Row::note(format!("q --repo {repo}: neither a registered project nor an existing directory"))));
        }
    }
    if let Some(name) = named {
        return in_project(ctx, &name, path);
    }
    if let (None, Some(outside)) = (&dir, path.as_ref().filter(|path| is_absolute(path) && repo_relative(root, path) == **path)) {
        if !ctx.local(".", outside).map_err(Stop::Message)?.exists() {
            return Err(Lost::Note(Row::note(format!("q --path {outside}: outside the index and not found on disk"))));
        }
        dir = path.take();
    }
    let Some(dir) = dir else {
        return Ok(Target { path: path.map(|path| repo_relative(root, &path)), root: root.to_string(), source: source.clone(), scanned: None, prefix: None });
    };
    let full = ctx.local(".", &dir).map_err(Stop::Message)?;
    if let Some((top, place)) = indexed_place(ctx, &full) {
        let inner = path.map(|path| repo_relative(&top, &path));
        let path = [Some(place), inner].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/");
        return Ok(Target { path: Some(path).filter(|path| !path.is_empty()), prefix: Some(top.clone()), root: top, source: Source::Repo, scanned: None });
    }
    let found = scan(ctx, &dir)?;
    let path = path.map(|path| repo_relative(&dir, &path));
    Ok(Target { source: Source::Listed(std::rc::Rc::clone(&found.index)), path, root: full.to_string(), scanned: Some((found, dir)), prefix: None })
}
