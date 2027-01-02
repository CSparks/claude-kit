//! Cargo judges a crate by file times alone, and trees that share a target folder overwrite each other's output. A ledger in
//! the target folder holds each repository's HEAD and the files that differed from it at the last build. Before a build every
//! file whose content differs from that record gets a new time, so cargo rebuilds those crates and no others
//! (scripts/broker/content-align.mjs). A tree that is no checkout is aligned by `align_extract`.

use std::collections::{BTreeMap, HashMap};
use std::fs::{File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use kit_base::jspath;
use kit_base::runner::{run_program, Program};
use kit_base::{jstext, Env};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Map, Value};

use crate::align_extract::align_extract;
use crate::untracked::{chosen, is_build_output};

const GITLINK: &str = "160000";
const KEY_CHARS: usize = 16;
const STATUS_CHARS: usize = 3;
const STORE: &str = ".ai";
const UNTRACKED: &str = "??";
/// A comparison of more files than this says so.
const ANNOUNCE_OVER: usize = 1_000;
const HASH_BATCH: usize = 500;
const HASH_WITHIN: Duration = Duration::from_secs(60);

/// The kind of tree that built last into a target folder. One kind's ledger says nothing of the other's builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Git,
    Extract,
}

impl Kind {
    fn name(self) -> &'static str {
        if self == Kind::Git { "git" } else { "extract" }
    }
}

pub fn content_dir(target_dir: &str) -> PathBuf {
    Path::new(target_dir).join("broker").join("content")
}

pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub fn write_json(path: &Path, value: &Value) -> io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let beside = PathBuf::from(format!("{}.{}.tmp", path.to_string_lossy(), std::process::id()));
    std::fs::write(&beside, jstext::to_json(value))?;
    std::fs::rename(&beside, path)
}

pub fn last_kind(target_dir: &str) -> Option<Kind> {
    let read = read_json(&content_dir(target_dir).join("last-build.json"))?;
    let name = read.get("kind")?.as_str()?.to_string();
    [Kind::Git, Kind::Extract].into_iter().find(|kind| kind.name() == name)
}

pub fn set_last_kind(target_dir: &str, kind: Kind) -> io::Result<()> {
    write_json(&content_dir(target_dir).join("last-build.json"), &json!({ "kind": kind.name() }))
}

/// Gives a file the time `when`; false when it is not there to be given one.
pub fn touch(path: &Path, when: SystemTime) -> bool {
    path.is_file() && File::options().write(true).open(path).and_then(|file| file.set_times(FileTimes::new().set_accessed(when).set_modified(when))).is_ok()
}

struct Git<'a>(&'a Env);

impl Git<'_> {
    /// What git prints, `None` when it fails.
    fn run(&self, args: &[&str], cwd: &Path, input: Option<&str>) -> Option<String> {
        let cwd = cwd.to_string_lossy();
        let ran = run_program(&Program { program: "git", args, cwd: &cwd, env: self.0, stdin: input.map(str::as_bytes), limit_ms: None });
        ran.succeeded().then(|| String::from_utf8_lossy(&ran.stdout).into_owned())
    }

    fn list(&self, args: &[&str], cwd: &Path) -> Vec<String> {
        records(&self.run(args, cwd, None).unwrap_or_default())
    }
}

fn records(text: &str) -> Vec<String> {
    text.split('\0').filter(|record| !record.is_empty()).map(str::to_string).collect()
}

/// A repository as it is now: its HEAD, and each file that differs from it with its content's hash, `None` when it is gone.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    head: String,
    overlay: BTreeMap<String, Option<String>>,
}

impl State {
    fn to_value(&self) -> Value {
        json!({ "head": self.head, "overlay": self.overlay })
    }

    fn from_value(value: &Value) -> Option<State> {
        let overlay = value.get("overlay")?.as_object()?.iter().map(|(path, hash)| (path.clone(), hash.as_str().map(str::to_string))).collect();
        Some(State { head: value.get("head")?.as_str()?.to_string(), overlay })
    }
}

/// The build's own folder as a path of the repository at `root`, `None` outside it.
fn target_in(root: &Path, target_dir: &str) -> Option<String> {
    let slashed = |path: &str| jspath::slashed(path).trim_end_matches('/').to_string();
    slashed(target_dir).strip_prefix(&format!("{}/", slashed(&root.to_string_lossy()))).map(str::to_string)
}

/// The hashes of `present`, asked for a batch at a time until the time for it is up.
fn hashes_of<'a>(git: &Git, root: &Path, present: &[&'a String]) -> HashMap<&'a String, String> {
    let began = Instant::now();
    let mut found = HashMap::new();
    for batch in present.chunks(HASH_BATCH) {
        if began.elapsed() >= HASH_WITHIN {
            eprintln!("[build-budget] stopped comparing after {} s: {} of {} files were compared", HASH_WITHIN.as_secs(), found.len(), present.len());
            break;
        }
        let input: String = batch.iter().map(|path| format!("{path}\n")).collect();
        let listed = git.run(&["hash-object", "--stdin-paths"], root, Some(&input)).unwrap_or_default();
        found.extend(batch.iter().copied().zip(listed.lines().map(str::to_string)));
    }
    found
}

fn overlay_of(git: &Git, root: &Path, target_dir: &str) -> BTreeMap<String, Option<String>> {
    let (mut paths, mut untracked) = (Vec::new(), Vec::new());
    let listed = git.list(&["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=all"], root);
    let mut records = listed.iter();
    while let Some(record) = records.next() {
        let (Some(status), Some(path)) = (record.get(..STATUS_CHARS - 1), record.get(STATUS_CHARS..)) else { continue };
        if !(path == STORE || path.starts_with(&format!("{STORE}/"))) {
            if status == UNTRACKED { &mut untracked } else { &mut paths }.push(path.to_string());
        }
        // The name before a rename follows as a record of its own.
        if status.contains(['R', 'C']) {
            records.next();
        }
    }
    let (compared, output, over) = chosen(untracked, target_in(root, target_dir).as_deref());
    paths.extend(compared);
    if paths.len() + output + over > ANNOUNCE_OVER {
        eprintln!(
            "[build-budget] comparing {} changed and untracked files of {} with the last build (left out: {output} in build output folders, {over} past the limit)",
            paths.len(),
            root.display()
        );
    }
    let present: Vec<&String> = paths.iter().filter(|path| root.join(path).is_file()).collect();
    let hash_of = hashes_of(git, root, &present);
    // A file that is there and was not hashed is left out: no hash says it is gone.
    let kept = paths.iter().filter(|path| hash_of.contains_key(path) || !root.join(path).is_file());
    kept.map(|path| (path.clone(), hash_of.get(path).cloned())).collect()
}

fn submodules_of(git: &Git, root: &Path) -> Vec<String> {
    let staged = git.list(&["ls-files", "--stage", "-z"], root);
    let links = staged.iter().filter(|record| record.starts_with(GITLINK)).filter_map(|record| record.split_once('\t').map(|(_, path)| path.to_string()));
    links.filter(|path| root.join(path).join(".git").exists()).collect()
}

/// The repository at `root` and those checked out inside it, by their path with a closing slash; the first is the empty one.
fn tree_state(git: &Git, root: &Path, prefix: &str, target_dir: &str, into: &mut Vec<(String, State)>) {
    let head = git.run(&["rev-parse", "HEAD"], root, None).unwrap_or_default().trim().to_string();
    into.push((prefix.to_string(), State { head, overlay: overlay_of(git, root, target_dir) }));
    for sub in submodules_of(git, root) {
        tree_state(git, &root.join(&sub), &format!("{prefix}{sub}/"), target_dir, into);
    }
}

fn hashes_at(git: &Git, root: &Path, head: &str, paths: &[&String]) -> HashMap<String, String> {
    if paths.is_empty() {
        return HashMap::new();
    }
    let input: String = paths.iter().map(|path| format!("{head}:{path}\n")).collect();
    let listed = git.run(&["cat-file", "--batch-check"], root, Some(&input)).unwrap_or_default();
    let blob = |line: &str| line.split_once(' ').filter(|(_, rest)| rest.starts_with("blob ")).map(|(hash, _)| hash.to_string());
    paths.iter().zip(listed.lines()).filter_map(|(path, line)| Some((path.to_string(), blob(line)?))).collect()
}

/// The paths whose content differs between two states of a repository, `None` when the earlier HEAD is unknown in it.
fn differing(git: &Git, root: &Path, before: &State, now: &State) -> Option<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    if before.head != now.head {
        paths = records(&git.run(&["diff", "--name-only", "-z", &before.head, &now.head], root, None)?);
    }
    // A record of an earlier runner may list build output, which this one never does.
    let listed_before = before.overlay.keys().filter(|path| now.overlay.contains_key(*path) || !is_build_output(path, None));
    paths.extend(listed_before.chain(now.overlay.keys()).cloned());
    paths.sort();
    paths.dedup();
    let hashes = |state: &State| {
        let plain: Vec<&String> = paths.iter().filter(|path| !state.overlay.contains_key(*path)).collect();
        let mut at_head: HashMap<String, Option<String>> = hashes_at(git, root, &state.head, &plain).into_iter().map(|(path, hash)| (path, Some(hash))).collect();
        at_head.extend(state.overlay.clone());
        at_head
    };
    let (was, is) = (hashes(before), hashes(now));
    paths.retain(|path| was.get(path).cloned().flatten() != is.get(path).cloned().flatten());
    Some(paths)
}

/// Aligns the sources `cwd` lies in with the last build into `target_dir`; the number of files given a new time.
pub fn align_sources(cwd: &str, target_dir: &str, env: &Env) -> io::Result<usize> {
    let git = Git(env);
    let here = Path::new(cwd);
    let top = git.run(&["rev-parse", "--show-toplevel"], here, None).unwrap_or_default().trim().to_string();
    if top.is_empty() || git.run(&["check-ignore", "-q", "--", cwd], Path::new(&top), None).is_some() {
        return align_extract(cwd, target_dir);
    }
    let top = Path::new(&top);
    let common = git.run(&["rev-parse", "--path-format=absolute", "--git-common-dir"], top, None).unwrap_or_default();
    let key = hash_of(common.trim().to_lowercase().as_bytes());
    let ledger = content_dir(target_dir).join(format!("{}.json", &key[..KEY_CHARS]));
    let mut now = Vec::new();
    tree_state(&git, top, "", target_dir, &mut now);
    let mut kept = match read_json(&ledger) {
        Some(Value::Object(kept)) => kept,
        _ => Map::new(),
    };
    let after_extract = last_kind(target_dir) == Some(Kind::Extract);
    let when = SystemTime::now();
    let mut touched = 0;
    for (prefix, state) in &now {
        let before = kept.get(prefix).and_then(State::from_value);
        if before.is_none() && !after_extract {
            continue;
        }
        let root = top.join(prefix);
        let changed = before.filter(|_| !after_extract).and_then(|before| differing(&git, &root, &before, state));
        let changed = changed.unwrap_or_else(|| git.list(&["ls-files", "-z"], &root));
        touched += changed.iter().filter(|path| touch(&root.join(path), when)).count();
    }
    kept.extend(now.iter().map(|(prefix, state)| (prefix.clone(), state.to_value())));
    write_json(&ledger, &Value::Object(kept))?;
    set_last_kind(target_dir, Kind::Git)?;
    Ok(touched)
}
