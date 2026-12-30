//! What a listed command would lose where it runs, as the text the refusal names; `None` when it loses nothing, or acts
//! outside a project that has adopted the workflow.

use std::path::Path;
use std::time::Duration;

use hook_core::Call;
use kit_base::exec::git_try_within;
use kit_base::jspath::{self, Style};
use kit_base::local_path::{is_local, leads_away};
use kit_base::{jstext, local_files};
use kit_base::paths::{adopted, git_root};
use kit_store::exclusions::path_excluded;

use crate::list::{Folder, Found, Risk};
use crate::CHECK_ID;

const SHOWN: usize = 5;
const GIT_LIMIT_MS: u64 = 10_000;
/// Kept back from the check's time to end a slow git and answer.
const ANSWER_TIME: Duration = Duration::from_secs(3);
/// Folders a tool fills again, or that are meant to be thrown away.
const THROWAWAY: &[&str] = &[
    "target", "node_modules", "dist", "build", "__pycache__", ".pytest_cache", ".cache", ".next", ".vite", ".turbo",
    "coverage", "tmp", "temp",
];

/// True when a path below a project's root is build output, temp or scratch.
pub fn throwaway(rel: &str) -> bool {
    rel.split(['/', '\\']).any(|part| {
        let part = part.to_ascii_lowercase();
        THROWAWAY.contains(&part.as_str()) || part.starts_with("target-") || part.starts_with(".next-") || part.contains("scratch")
    })
}

struct Lost {
    untracked: bool,
    path: String,
}

fn parsed(listing: &str) -> Vec<Lost> {
    listing
        .lines()
        .filter_map(|line| {
            let (letters, path) = (line.get(..2)?, line.get(3..)?);
            let path = path.rsplit(" -> ").next().unwrap_or(path).trim_matches('"');
            Some(Lost { untracked: matches!(letters, "??" | "!!"), path: path.to_string() })
        })
        .collect()
}

fn named(what: &str, root: &str, paths: &[String]) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    let more = paths.len().saturating_sub(SHOWN);
    let tail = if more == 0 { String::new() } else { format!(" and {more} more") };
    let shown = paths[..paths.len() - more].join(", ");
    Some(format!("{} {what} in {root}: {shown}{tail}", paths.len()))
}

/// Git's output within what is left of the check's time, so its silence is answered here and not by the time limit.
fn run(args: &[&str], dir: &str, call: &Call) -> Result<String, String> {
    let left = u64::try_from(call.time_left().saturating_sub(ANSWER_TIME).as_millis()).unwrap_or(GIT_LIMIT_MS);
    if left == 0 {
        return Err("no time left to ask git".to_string());
    }
    let done = git_try_within(args, dir, &call.env, left.min(GIT_LIMIT_MS));
    if done.ok {
        return Ok(done.out);
    }
    Err(jstext::trim(&done.out).to_string())
}

/// `git status` of `paths` as git resolves them from `dir`; `extra` picks which unknown files are listed.
fn status(dir: &str, extra: &[&str], paths: &[&str], call: &Call) -> Result<Vec<Lost>, String> {
    let mut args = vec!["-c", "core.quotePath=false", "status", "--porcelain=v1"];
    args.extend(extra);
    args.push("--");
    args.extend(paths);
    Ok(parsed(&run(&args, dir, call)?))
}

/// Changes to tracked files under `paths`, or anywhere when there are none: all of them with `staged`, else those the
/// index does not hold.
fn changes(dir: &str, paths: &[String], staged: bool, call: &Call) -> Result<Vec<String>, String> {
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut args = vec!["-c", "core.quotePath=false", "status", "--porcelain=v1", "--untracked-files=no", "--"];
    args.extend(paths);
    let listing = run(&args, dir, call)?;
    let lines = listing.lines().filter(|line| staged || line.get(1..2) != Some(" ")).collect::<Vec<_>>().join("\n");
    Ok(parsed(&lines).into_iter().map(|lost| lost.path).collect())
}

/// The paths of a `checkout`: what follows `--`, else the arguments that name something on disk. The first of several
/// that names nothing is the commit they are taken from.
fn checkout_paths(dir: &str, args: &[String], paths: Option<&[String]>) -> Option<(Vec<String>, bool)> {
    if let Some(paths) = paths {
        return Some((paths.to_vec(), !args.is_empty()));
    }
    let style = Style::native();
    let on_disk = |arg: &String| {
        let full = jspath::resolve(style, dir, &[arg]);
        arg.contains(['*', '?']) || leads_away(&full) || local_files::exists(&full)
    };
    let from_commit = args.len() > 1 && !on_disk(&args[0]);
    let paths: Vec<String> = args[usize::from(from_commit)..].iter().filter(|a| from_commit || on_disk(a)).cloned().collect();
    (!paths.is_empty()).then_some((paths, from_commit))
}

/// `name` against a pattern of `*` and `?`, as a shell matches one path part.
fn glob_matches(pattern: &[u8], name: &[u8]) -> bool {
    let (mut p, mut n) = (0, 0);
    // The last `*`, and where in the name what follows it is tried: only that star ever has to take one more.
    let mut star = None;
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == b'?' || c.eq_ignore_ascii_case(&name[n]) => (p, n) = (p + 1, n + 1),
            _ => {
                let Some((at, from)) = star else { return false };
                star = Some((at, from + 1));
                (p, n) = (at + 1, from + 1);
            }
        }
    }
    pattern[p..].iter().all(|&c| c == b'*')
}

/// The folder `path` names now, by its own name; an error where a link leads to another machine.
fn standing(path: &str) -> Result<Option<String>, String> {
    if leads_away(path) {
        return Err(format!("{path} goes through a link that leads to another machine or cannot be read"));
    }
    Ok(jspath::realpath(path).filter(|real| local_files::is_dir(real)))
}

/// The folders on disk a delete operand names. A share is not asked: that would reach the other machine.
fn on_disk(folder: &Folder) -> Result<Vec<String>, String> {
    let style = Style::native();
    if !is_local(&folder.path, style) {
        return Ok(Vec::new());
    }
    if !folder.path.contains(['*', '?']) {
        return Ok(standing(&folder.path)?.map(|_| folder.path.clone()).into_iter().collect());
    }
    let parent = jspath::dirname(style, &folder.path);
    let Some(pattern) = folder.path.get(parent.len()..).map(|p| p.trim_start_matches(['/', '\\'])) else { return Ok(Vec::new()) };
    let Some(real) = standing(&parent)? else { return Ok(Vec::new()) };
    let entries = local_files::entries(&real).map_err(|why| format!("{parent} cannot be listed: {why}"))?;
    let named = entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| (!name.starts_with('.') || pattern.starts_with('.')) && glob_matches(pattern.as_bytes(), name.as_bytes()))
        .map(|name| jspath::join(style, &[&parent, &name]));
    Ok(named.collect())
}

/// `path` below `base`, with `/`; `None` when it is not at or under it.
fn below(base: &str, path: &str) -> Option<String> {
    let style = Style::native();
    let slashed = |p: &str| {
        let real = jspath::realpath(p).unwrap_or_else(|| p.to_string());
        jspath::slashed(&jspath::resolve(style, &real, &[])).trim_end_matches('/').to_string()
    };
    let (base, path) = (slashed(base), slashed(path));
    let head = path.get(..base.len())?;
    let same = if cfg!(windows) { head.eq_ignore_ascii_case(&base) } else { head == base };
    let rest = &path[base.len()..];
    (same && (rest.is_empty() || rest.starts_with('/'))).then(|| rest.trim_start_matches('/').to_string())
}

/// What deleting one folder would lose.
fn folder_loss(dir: &str, contents: bool, call: &Call) -> Result<Option<String>, String> {
    if below(&call.env.temp_dir(), dir).is_some() {
        return Ok(None);
    }
    let history = |root: &str| Some(format!("the git history and every uncommitted file of the checkout {root}"));
    // The session's own checkout inside the folder goes with it.
    let session = Some(git_root(&call.cwd, &call.env)).filter(|root| adopted(root));
    if let Some(root) = session.filter(|root| below(dir, root).is_some()) {
        if !contents || below(&root, dir).is_none() {
            return Ok(history(&root));
        }
    }
    // Git finds no work tree from inside `.git`, so that folder is judged by the one holding it.
    let git_folder = Path::new(dir).file_name().is_some_and(|name| name.eq_ignore_ascii_case(".git"));
    let start = if git_folder { jspath::dirname(Style::native(), dir) } else { dir.to_string() };
    let Some(root) = Some(git_root(&start, &call.env)).filter(|root| adopted(root)) else { return Ok(None) };
    let Some(rel) = below(&root, dir) else { return Ok(None) };
    if rel == ".git" || (rel.is_empty() && !contents) {
        return Ok(history(&root));
    }
    if rel.starts_with(".git/") || throwaway(&rel) || (!rel.is_empty() && path_excluded(&root, CHECK_ID, dir)) {
        return Ok(None);
    }
    let pathspec = if rel.is_empty() { "." } else { &rel };
    let lost: Vec<String> = status(&root, &["--ignored", "--untracked-files=normal"], &[pathspec], call)?
        .into_iter()
        .filter(|lost| {
            let inside = lost.path.strip_prefix(&rel).unwrap_or(&lost.path).trim_start_matches('/');
            !(lost.untracked && (throwaway(&lost.path) || (contents && inside.starts_with('.'))))
        })
        .map(|lost| lost.path)
        .collect();
    Ok(named("file(s) git cannot bring back", &root, &lost))
}

fn measured(found: &Found, call: &Call) -> Result<Option<String>, String> {
    if let Risk::Folders(folders) = &found.risk {
        for folder in folders {
            for dir in on_disk(folder)? {
                if let Some(lost) = folder_loss(&dir, folder.contents, call)? {
                    return Ok(Some(lost));
                }
            }
        }
        return Ok(None);
    }
    let Some(dir) = found.dir.as_deref().filter(|dir| is_local(dir, Style::native())) else { return Ok(None) };
    if standing(dir)?.is_none() {
        return Ok(None);
    }
    let Some(root) = Some(git_root(dir, &call.env)).filter(|root| adopted(root)) else { return Ok(None) };
    let uncommitted = "uncommitted file(s)";
    Ok(match &found.risk {
        Risk::AllChanges => named(uncommitted, &root, &changes(&root, &[], true, call)?),
        Risk::Checkout { args, paths } => match checkout_paths(dir, args, paths.as_deref()) {
            Some((paths, staged)) => named(uncommitted, &root, &changes(dir, &paths, staged, call)?),
            None => None,
        },
        Risk::Paths { paths, staged } => named(uncommitted, &root, &changes(dir, paths, *staged, call)?),
        Risk::Untracked(args) => {
            let mut dry = vec!["-c", "core.quotePath=false", "clean"];
            dry.extend(args.iter().map(String::as_str));
            let gone: Vec<String> = run(&dry, dir, call)?
                .lines()
                .filter_map(|line| line.strip_prefix("Would remove "))
                .filter(|path| !throwaway(path))
                .map(str::to_string)
                .collect();
            named("file(s) git does not hold", &root, &gone)
        }
        Risk::Stash => {
            let list = run(&["stash", "list"], dir, call)?;
            let entries: Vec<String> = list.lines().map(str::to_string).collect();
            named("stashed change set(s)", &root, &entries)
        }
        Risk::Remote => Some(format!("commits on the remote that {root} does not hold")),
        Risk::Folders(_) => None,
    })
}

/// True for a delete of nothing but temp folders and, below the session's folder, throwaway ones, judged by the paths alone.
pub fn none_by_text(found: &Found, call: &Call) -> bool {
    let Risk::Folders(folders) = &found.risk else { return false };
    let slashed = |path: &str| jspath::slashed(&jspath::resolve(Style::native(), path, &[])).to_ascii_lowercase();
    let (temp, here) = (slashed(&call.env.temp_dir()), slashed(&call.cwd));
    folders.iter().all(|folder| {
        let path = slashed(&folder.path);
        let under = |base: &str| path.strip_prefix(base).filter(|rest| rest.starts_with('/')).map(str::to_string);
        under(&temp).is_some() || under(&here).is_some_and(|rel| throwaway(&rel))
    })
}

pub fn of(found: &Found, call: &Call) -> Option<String> {
    measured(found, call)
        .unwrap_or_else(|why| Some(format!("an unknown amount of work: git could not say what is uncommitted ({why}).")))
}
