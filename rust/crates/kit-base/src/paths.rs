//! The thing a path belongs to (git root, project, `.ai` store, central data repo) and the path classes every quality
//! gate shares. Paths are absolute; `git_root` takes the directory the hook or its command acts in. A path off the local
//! drives, by itself or by a link on its way, belongs to nothing: it is not opened and git is not started there.

use crate::env::Env;
use crate::exec::git_try;
use crate::jspath::{self, Style};
use crate::jstext;
use crate::local_files::{exists, is_dir, read};
use crate::local_path::LocalPath;
use crate::repo_fs::{leads_away, repo_top, GIT_ENV};
use crate::repo_git::{at_top, place_of, Outside};

const TOP: [&str; 2] = ["rev-parse", "--show-toplevel"];
/// How `ls-files --stage` starts the line of a submodule.
const SUBMODULE_MODE: &str = "160000 ";

/// Why git told nothing.
enum Untold {
    NoRepo,
    /// It failed or was not started, and what is known of it.
    Failed(String),
}

/// `env` with what `GIT_DIR` and its companions name for a git started in `dir` as full paths; `None` when one leads off the
/// local drives. With `/`: beside a file named with `\` git does not find the folder the file names. The work tree is `dir`
/// where none is named, as git has it, whatever the repository's own `core.worktree` says.
fn with_judged_places(dir: &str, env: &Env) -> Option<Env> {
    let mut judged = env.clone();
    judged.set("GIT_WORK_TREE", &jspath::slashed(dir));
    for name in ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE"] {
        if let Some(value) = env.non_empty(name) {
            let place = LocalPath::of(value, dir).filter(|place| !leads_away(place.as_str()))?;
            judged.set(name, &jspath::slashed(place.as_str()));
        }
    }
    Some(judged)
}

/// The top git tells of the folder `dir`: of the repository `GIT_DIR` names, else of the one that holds it. It is not asked
/// where that would lead it to another machine.
fn told_top(dir: &str, env: &Env) -> Result<String, Untold> {
    let failed = |why: &str| Untold::Failed(format!("{dir} {why}"));
    let real = jspath::realpath(dir).ok_or_else(|| failed("is no folder of a local drive"))?;
    let answer = if env.non_empty("GIT_DIR").is_some() {
        let away = "would be asked about by a GIT_DIR, GIT_COMMON_DIR or GIT_WORK_TREE off the local drives";
        git_try(&TOP, &real, &with_judged_places(&real, env).ok_or_else(|| failed(away))?)
    } else {
        let refused = |why: Outside| if why == Outside::NoRepo { Untold::NoRepo } else { failed("is in no work tree of a local drive that git accepts") };
        let top = place_of(&real).map_err(refused)?.top;
        let (before, env) = at_top(&top, env).map_err(refused)?;
        git_try(&[&before[..], &TOP].concat(), &top, &env)
    };
    if answer.ok { Ok(jstext::trim(&answer.out).to_string()) } else { Err(Untold::Failed(answer.out)) }
}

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

/// `dir` and each folder above it, nearest first.
fn ancestors(dir: &str) -> impl Iterator<Item = String> {
    std::iter::successors(Some(dir.to_string()), |at| {
        let parent = dirname(at);
        (parent != *at).then_some(parent)
    })
}

/// The work tree holding `cwd`, "" when none. Git is asked only where the folders cannot say.
pub fn git_root(cwd: &str, env: &Env) -> String {
    let find = |env: &Env| repo_top(cwd, env).unwrap_or_else(|| told_top(cwd, env).unwrap_or_default());
    // A caller that points git elsewhere asks another question than the event's.
    if GIT_ENV.iter().any(|name| env.non_empty(name).is_some()) { find(env) } else { env.once("git_root", cwd, find) }
}

/// The superproject of the repo at `root`, "" when none: the repository around it whose index lists it as a submodule. Git's
/// own question for it starts a second git, which goes where the outer repository's settings say.
pub fn superproject_of(root: &str, env: &Env) -> String {
    let find = || {
        let real = jspath::realpath(root)?;
        let outer = place_of(&dirname(&real)).ok()?;
        let name = jspath::basename(Style::native(), &real);
        let rel = if outer.below.is_empty() { name.to_string() } else { format!("{}/{name}", outer.below) };
        let (before, env) = at_top(&outer.top, env).ok()?;
        let listed = git_try(&[&before[..], &["--literal-pathspecs", "ls-files", "--stage", "-z", "--", &rel]].concat(), &outer.top, &env);
        (listed.ok && listed.out.starts_with(SUBMODULE_MODE)).then_some(outer.top)
    };
    find().unwrap_or_default()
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
    // No repo by `repo_top` can also be a bare one or one that leads away.
    if let Some(top) = repo_top(&dir, env).filter(|top| !top.is_empty()) {
        return Ok(top);
    }
    match told_top(&dir, env) {
        Ok(top) => Ok(top),
        Err(Untold::NoRepo) => Ok(String::new()),
        Err(Untold::Failed(why)) => {
            let said: Vec<u16> = jstext::trim(&why).encode_utf16().take(ERROR_UNITS).collect();
            Err(format!("git could not be run in {dir}: {}", String::from_utf16_lossy(&said)))
        }
    }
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
