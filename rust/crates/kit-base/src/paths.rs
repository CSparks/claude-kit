//! The thing a path belongs to (git root, project, `.ai` store, central data repo) and the path classes every quality
//! gate shares. Paths are absolute; `git_root` takes the directory the hook or its command acts in. A path off the local
//! drives, by itself or by a link on its way, belongs to nothing: it is not opened and git is not started there.

use crate::env::Env;
use crate::exec::{git_try, GitOutcome};
use crate::jspath::{self, Style};
use crate::jstext;
use crate::local_files::{exists, is_dir, read};
use crate::local_files::stays_local;
use crate::repo_fs::{holder_of, repo_top, Holder, GIT_ENV};
use crate::repo_git::{self, Outside};

const ROOT_MARKERS: &[&str] = &["package.json", "pyproject.toml", "Cargo.toml", "go.mod", "CMakeLists.txt", ".git"];
const VENDORED_DIRS: &[&str] = &["node_modules", "vendor", ".venv", "venv", "dist", "build", "target", ".git"];
const LOCK_ENDINGS: &[&str] = &[".lock", ".sum", "package-lock.json", "pnpm-lock.yaml"];
const ERROR_UNITS: usize = 200;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

const NO_REPO: &str = "not a git repository";

/// What git says of the folder `dir`, asked in its real place: of the repository `GIT_DIR` names, else of the one that holds
/// it, and not at all where that would lead git to another machine.
fn ask_git(args: &[&str], dir: &str, env: &Env) -> GitOutcome {
    let untold = |out: String| GitOutcome { ok: false, out };
    let Some(real) = jspath::realpath(dir) else { return untold(format!("{dir} is no folder of a local drive")) };
    if let Some(named) = env.non_empty("GIT_DIR") {
        let git_dir = jspath::resolve(Style::native(), &real, &[named]);
        return if stays_local(&git_dir) { git_try(args, &real, env) } else { untold(format!("GIT_DIR {named} is no folder of a local drive")) };
    }
    match repo_git::named(&real, env) {
        Ok((before, env)) => git_try(&before.iter().map(String::as_str).chain(args.iter().copied()).collect::<Vec<_>>(), &real, &env),
        Err(Outside::NoRepo) => untold(NO_REPO.to_string()),
        Err(Outside::Refused) => untold(format!("{dir} is in no work tree of a local drive that git accepts")),
    }
}

/// The trimmed answer, "" for none.
fn told_by_git(args: &[&str], dir: &str, env: &Env) -> String {
    let told = ask_git(args, dir, env);
    if told.ok { jstext::trim(&told.out).to_string() } else { String::new() }
}

/// `dir` and each folder above it, nearest first.
fn ancestors(dir: &str) -> impl Iterator<Item = String> {
    std::iter::successors(Some(dir.to_string()), |at| {
        let parent = dirname(at);
        (parent != *at).then_some(parent)
    })
}

/// The work tree holding `cwd`, "" when none. Git is asked only where the folders cannot say.
pub fn git_root(cwd: &str, env: &Env) -> String {
    let find = |env: &Env| repo_top(cwd, env).unwrap_or_else(|| told_by_git(&["rev-parse", "--show-toplevel"], cwd, env));
    // A caller that points git elsewhere asks another question than the event's.
    if GIT_ENV.iter().any(|name| env.non_empty(name).is_some()) { find(env) } else { env.once("git_root", cwd, find) }
}

/// The superproject of the repo at `root`, "" when none.
pub fn superproject_of(root: &str, env: &Env) -> String {
    // Git looks for this one by itself, upward from the folder above.
    if !matches!(holder_of(&dirname(root)), Holder::Repo { .. }) {
        return String::new();
    }
    told_by_git(&["rev-parse", "--show-superproject-working-tree"], root, env)
}

/// The nearest ancestor of `file` that is an existing directory.
fn nearest_directory(file: &str) -> String {
    let mut dir = dirname(file);
    while !is_dir(&dir) && dirname(&dir) != dir {
        dir = dirname(&dir);
    }
    dir
}

pub fn git_root_of_file(file: &str, env: &Env) -> String {
    git_root(&nearest_directory(file), env)
}

/// `git_root_of_file` telling "no repository here" (`Ok("")`) from a git call that failed (`Err`).
pub fn git_root_of_file_checked(file: &str, env: &Env) -> Result<String, String> {
    let dir = nearest_directory(file);
    // No repo in the folders can also be a bare one: only git tells that from none.
    if let Some(top) = repo_top(&dir, env).filter(|top| !top.is_empty()) {
        return Ok(top);
    }
    let found = ask_git(&["rev-parse", "--show-toplevel"], &dir, env);
    if found.ok {
        return Ok(jstext::trim(&found.out).to_string());
    }
    if found.out.to_ascii_lowercase().contains(NO_REPO) {
        return Ok(String::new());
    }
    let said: Vec<u16> = jstext::trim(&found.out).encode_utf16().take(ERROR_UNITS).collect();
    Err(format!("git could not be run in {dir}: {}", String::from_utf16_lossy(&said)))
}

/// True when the repo has adopted the workflow: `.ai/` or a root `ROADMAP.md`.
pub fn adopted(root: &str) -> bool {
    !root.is_empty() && (exists(&join(&[root, ".ai"])) || exists(&join(&[root, "ROADMAP.md"])))
}

fn pointer_name(text: &str) -> Option<&str> {
    text.split(['\n', '\r', '\u{2028}', '\u{2029}']).find_map(|line| {
        let value = line.strip_prefix("project:")?;
        let trimmed = value.trim_start_matches([' ', '\t']);
        if !trimmed.is_empty() {
            Some(trimmed)
        } else {
            (!value.is_empty()).then_some(value)
        }
    })
}

/// True for a name that is one folder below wherever it is joined: no separator, drive, control character, `.` or `..`.
fn is_plain_component(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.chars().any(|c| matches!(c, '/' | '\\' | ':') || c.is_control())
}

/// The `.claude-project` pointer's name when it is one plain path component, else the folder's name.
pub fn project_name(root: &str) -> String {
    if let Ok(bytes) = read(&join(&[root, ".claude-project"])) {
        if let Some(name) = pointer_name(&String::from_utf8_lossy(&bytes)).map(jstext::trim).filter(|n| is_plain_component(n)) {
            return name.to_string();
        }
    }
    jspath::basename(Style::native(), root).to_string()
}

/// The central data repo holding this project's `.ai` (the junction target), `None` when `.ai` is in the repo or absent.
pub fn central_data_root(project_root: &str, env: &Env) -> Option<String> {
    let ai = join(&[project_root, ".ai"]);
    let target = jspath::realpath(&ai)?;
    let top = git_root(&target, &env.git_by_folder());
    (!top.is_empty() && jspath::realpath(&top)? != jspath::realpath(project_root)?).then_some(top)
}

/// The nearest ancestor holding `.ai/config.yml`: the project whose store a file belongs to.
pub fn store_root(start: &str) -> Option<String> {
    ancestors(start).find(|dir| exists(&join(&[dir, ".ai", "config.yml"])))
}

/// The nearest ancestor holding a project marker, else `start`.
pub fn project_root(start: &str) -> String {
    ancestors(start)
        .find(|dir| ROOT_MARKERS.iter().any(|marker| exists(&join(&[dir, marker]))))
        .unwrap_or_else(|| start.to_string())
}

/// True inside a generated or dependency tree (a slashed folder name in the middle of the path).
pub fn is_vendored(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.len() > 2 && parts[1..parts.len() - 1].iter().any(|part| VENDORED_DIRS.contains(part))
}

/// True for a lockfile or dependency manifest no content check should read.
pub fn is_lockfile(path: &str) -> bool {
    LOCK_ENDINGS.iter().any(|ending| path.ends_with(ending))
}

/// True for a path inside a project's `.ai` store.
pub fn is_store_path(path: &str) -> bool {
    let path = jspath::slashed(path);
    path.starts_with(".ai/") || path.contains("/.ai/")
}

/// The lowercased extension of the path's last part, "" when none.
pub fn file_ext(path: &str) -> String {
    let slashed = jspath::slashed(path);
    let base = jspath::basename(Style::native(), &slashed);
    base.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()).unwrap_or_default()
}
