//! Which files the index covers and what changed since it last looked (scripts/code-index-source.mjs). Git is the change
//! signal: one `git status` per root and the commit it was taken at, so a warm call never walks the tree.

use std::collections::{HashMap, HashSet};
use std::fs;

use kit_base::stat_cache::mtime_ms;
use kit_base::tree_walk::SKIP_DIRS;
use kit_base::Env;
use kit_store::dispatch::code_index_extract::classify;
use kit_store::tickets::js_text::locale_compare;
use serde_json::{json, Map, Value};

use super::git::output_text;
use super::parallel;
use crate::ctx::{exists, join, relative, Ctx};

const MAX_BYTES: u64 = 1_500_000;
const PROBE_BYTES: u64 = 4096;
const STORES: [&str; 5] = ["tickets", "decisions", "notes", "questions", "inbox"];
const SESSION_FILE: &str = "SESSION.md";
const GIT_IGNORE: &str = ".gitignore";
/// Build and cache folders whose untracked files are never indexed, unless they lie under a `src` folder.
const SCRATCH: [&str; 8] = ["target", "node_modules", "dist", "build", "out", "coverage", "__pycache__", ".cache"];
/// Submodules are roots of their own, so the repo around them skips them.
const STATUS: [&str; 7] = ["status", "--porcelain=v2", "--branch", "-unormal", "-z", "--no-renames", "--ignore-submodules=all"];
const COMMIT_HEADER: &str = "# branch.oid ";
const UNTRACKED: &str = "? ";
/// How many fields stand before the path of a changed and of an unmerged entry.
const CHANGED_FIELDS: usize = 8;
const UNMERGED_FIELDS: usize = 10;
const NO_EXTENSION: &str = "(no extension)";

/// A tree the index covers: the repo, or a framework submodule whose files carry its path as a prefix.
#[derive(Clone, Debug)]
pub struct Root {
    pub dir: String,
    pub prefix: String,
}

#[derive(Clone, Debug, Default)]
pub struct File {
    pub rel: String,
    pub abs: String,
    pub kind: String,
    pub lang: String,
    pub mtime: f64,
    pub size: u64,
}

pub fn roots(ctx: &Ctx, root: &str) -> Vec<Root> {
    let frameworks = ctx.frameworks(root).into_iter().filter(|framework| exists(&framework.dir));
    let own = Root { dir: root.to_string(), prefix: String::new() };
    std::iter::once(own).chain(frameworks.map(|framework| Root { prefix: format!("{}/", relative(root, &framework.dir)), dir: framework.dir })).collect()
}

fn is_scratch(path: &str) -> bool {
    let folders = path.rsplit_once('/').map_or("", |(folders, _)| folders);
    folders.split('/').take_while(|folder| *folder != "src").any(|folder| SCRATCH.contains(&folder))
}

/// The commit of a root and its paths that differ from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub head: String,
    pub dirty: Vec<String>,
}

/// The state without its untracked paths, and those beside it; one that ends in a slash is a whole folder.
fn state(out: &str) -> (State, Vec<String>) {
    let (mut found, mut untracked) = (State::default(), Vec::new());
    let path_after = |entry: &str, fields: usize| entry.splitn(fields + 1, ' ').nth(fields).unwrap_or_default().to_string();
    for entry in out.split('\0') {
        if let Some(head) = entry.strip_prefix(COMMIT_HEADER) {
            found.head = head.to_string();
        } else if entry.starts_with("1 ") {
            found.dirty.push(path_after(entry, CHANGED_FIELDS));
        } else if entry.starts_with("u ") {
            found.dirty.push(path_after(entry, UNMERGED_FIELDS));
        } else if let Some(path) = entry.strip_prefix(UNTRACKED).filter(|path| !is_scratch(path)) {
            untracked.push(path.to_string());
        }
    }
    (found, untracked)
}

/// The state of one root, an untracked folder given as the files in it. Git is asked for the folders first: to list each file
/// of a scratch folder only to drop it takes most of the time. The paths stand as `git status -uall` lists them, which is how
/// the JavaScript stores them in the same index.
fn state_of(dir: &str, env: &Env) -> Option<State> {
    let (mut found, untracked) = state(&output_text(dir, &STATUS, env)?);
    let (folders, mut files): (Vec<String>, Vec<String>) = untracked.into_iter().partition(|path| path.ends_with('/'));
    if !folders.is_empty() {
        let list = ["--literal-pathspecs", "ls-files", "-o", "--exclude-standard", "-z", "--"];
        let args: Vec<&str> = list.into_iter().chain(folders.iter().map(String::as_str)).collect();
        let listed = output_text(dir, &args, env)?;
        files.extend(listed.split('\0').filter(|path| !path.is_empty() && !is_scratch(path)).map(str::to_string));
        files.sort();
    }
    found.dirty.extend(files);
    Some(found)
}

/// The state of every root by its prefix, asked at once; `None` when one is no git repo.
pub fn states(roots: &[Root], env: &Env) -> Option<Vec<(String, State)>> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = roots.iter().map(|root| scope.spawn(|| state_of(&root.dir, env))).collect();
        let answers: Vec<_> = asked.into_iter().map(|asked| asked.join().ok().flatten()).collect();
        roots.iter().zip(answers).map(|(root, state)| Some((root.prefix.clone(), state?))).collect()
    })
}

pub fn states_json(states: &[(String, State)]) -> Value {
    let entry = |(prefix, state): &(String, State)| (prefix.clone(), json!({ "head": state.head, "dirty": state.dirty }));
    Value::Object(states.iter().map(entry).collect::<Map<_, _>>())
}

pub fn states_from(value: &Value) -> HashMap<String, State> {
    let read = |state: &Value| State {
        head: state["head"].as_str().unwrap_or_default().to_string(),
        dirty: state["dirty"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
    };
    value.as_object().into_iter().flatten().map(|(prefix, state)| (prefix.clone(), read(state))).collect()
}

fn is_ignore_file(path: &str) -> bool {
    path.rsplit('/').next() == Some(GIT_IGNORE)
}

/// The paths to look at again since `before`; `None` means list everything. An ignore file that became dirty, became clean
/// or moved with the commit can hide whole trees git then never reports.
pub fn changed(roots: &[Root], before: &HashMap<String, State>, now: &[(String, State)], env: &Env) -> Option<HashSet<String>> {
    let mut paths = HashSet::new();
    for (root, (_, now)) in roots.iter().zip(now) {
        let before = before.get(&root.prefix)?;
        let flipped = |path: &String| is_ignore_file(path) && before.dirty.contains(path) != now.dirty.contains(path);
        if before.dirty.iter().chain(&now.dirty).any(flipped) {
            return None;
        }
        paths.extend(before.dirty.iter().chain(&now.dirty).map(|path| format!("{}{path}", root.prefix)));
        if !before.head.is_empty() && before.head != now.head {
            let diff = output_text(&root.dir, &["diff", "--name-only", "-z", "--no-renames", &before.head, &now.head], env)?;
            for path in diff.split('\0').filter(|path| !path.is_empty()) {
                if is_ignore_file(path) {
                    return None;
                }
                paths.insert(format!("{}{path}", root.prefix));
            }
        }
    }
    Some(paths)
}

/// Is `rel` an item of a work store: `.ai/<store>/<name>.md`.
fn is_store_item(rel: &str) -> bool {
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or_default();
    let store = parts.next().unwrap_or_default();
    name.len() > ".md".len() && name.ends_with(".md") && !store.is_empty() && parts.next() == Some(".ai")
}

fn class_of(rel: &str) -> Option<(&'static str, &'static str)> {
    if is_store_item(rel) { Some(("ticket", "md")) } else { classify(rel).map(|class| (class.kind, class.lang)) }
}

/// The file at `rel`, or `None` when it is not one the index holds.
pub fn describe(root: &str, rel: &str) -> Option<File> {
    let (kind, lang) = class_of(rel)?;
    let abs = join(&[root, rel]);
    let meta = fs::metadata(&abs).ok().filter(|meta| meta.is_file() && meta.len() <= MAX_BYTES)?;
    Some(File { rel: rel.to_string(), abs, kind: kind.to_string(), lang: lang.to_string(), mtime: mtime_ms(&meta), size: meta.len() })
}

fn entries(dir: &str) -> Vec<(String, fs::FileType)> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().filter_map(|entry| Some((entry.file_name().to_string_lossy().into_owned(), entry.file_type().ok()?))).collect()
}

fn walk(dir: &str, rel: &str, out: &mut Vec<String>) {
    for (name, kind) in entries(dir) {
        let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if kind.is_file() {
            out.push(child);
        } else if kind.is_dir() && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
            let dir = join(&[dir, &name]);
            // Another repo is indexed only as a framework of this one.
            if !exists(&join(&[&dir, ".git"])) {
                walk(&dir, &child, out);
            }
        }
    }
}

/// The work-store items of a root, read directly: its `.ai` may be a link git does not follow.
pub fn store_items(root: &Root) -> Vec<String> {
    let items = |store: &&str| {
        let names = entries(&join(&[&root.dir, ".ai", store])).into_iter().map(|(name, _)| name).filter(|name| name.ends_with(".md"));
        names.map(|name| format!("{}.ai/{store}/{name}", root.prefix)).collect::<Vec<_>>()
    };
    STORES.iter().flat_map(items).collect()
}

/// The configs and the session file directly in a root's `.ai`: searched, though no items.
pub fn store_files(root: &Root) -> Vec<String> {
    let searched = |name: &str| name == SESSION_FILE || classify(name).is_some_and(|class| class.kind == "config");
    let files = entries(&join(&[&root.dir, ".ai"])).into_iter().filter(|(name, kind)| kind.is_file() && searched(name));
    files.map(|(name, _)| format!("{}.ai/{name}", root.prefix)).collect()
}

/// Every path of a root, indexed or not.
fn universe(root: &Root, env: &Env) -> Vec<String> {
    let listed = output_text(&root.dir, &["ls-files", "-t", "-co", "--exclude-standard", "-z"], env);
    let code: Vec<String> = match listed {
        // Each entry is a tag, a space and the path.
        Some(out) => {
            let kept = |entry: &&str| !entry.is_empty() && !entry.strip_prefix(UNTRACKED).is_some_and(is_scratch);
            out.split('\0').filter(kept).map(|entry| entry.get(UNTRACKED.len()..).unwrap_or_default().to_string()).collect()
        }
        None => {
            let mut out = Vec::new();
            walk(&root.dir, "", &mut out);
            out
        }
    };
    code.into_iter().map(|path| format!("{}{path}", root.prefix)).chain(store_items(root)).chain(store_files(root)).collect()
}

/// Every file the index holds.
pub fn list(root: &str, roots: &[Root], env: &Env) -> Vec<File> {
    let mut seen = HashSet::new();
    let paths: Vec<String> = roots.iter().flat_map(|of| universe(of, env)).filter(|rel| seen.insert(rel.clone())).collect();
    parallel::map(&paths, |rel| describe(root, rel)).into_iter().flatten().collect()
}

/// True for bytes that hold no NUL near their start.
pub fn is_text(bytes: &[u8]) -> bool {
    !bytes.iter().take(PROBE_BYTES as usize).any(|byte| *byte == 0)
}

/// [`is_text`] of a file, `None` for one that cannot be read.
pub fn is_text_file(path: &str) -> Option<bool> {
    use std::io::Read;
    let mut start = Vec::new();
    fs::File::open(path).ok()?.take(PROBE_BYTES).read_to_end(&mut start).ok()?;
    Some(is_text(&start))
}

/// What the index leaves out on purpose: the text file types it does not read with their counts, most first, and the files
/// over its size cap. A type whose first file is binary is not listed.
pub fn left_out(ctx: &Ctx, root: &str) -> (Vec<(String, usize)>, Vec<String>) {
    let mut counts: HashMap<String, (usize, bool)> = HashMap::new();
    let all = roots(ctx, root).iter().flat_map(|of| universe(of, &ctx.env)).filter(|rel| !is_store_item(rel)).collect::<Vec<_>>();
    let (indexed, skipped): (Vec<String>, Vec<String>) = all.into_iter().partition(|rel| classify(rel).is_some());
    for rel in skipped {
        let name = rel.rsplit('/').next().unwrap_or_default();
        let extension = name.rsplit_once('.').map_or_else(|| NO_EXTENSION.to_string(), |(_, ext)| format!(".{}", ext.to_lowercase()));
        counts.entry(extension).or_insert_with(|| (0, is_text_file(&join(&[root, &rel])).unwrap_or(false))).0 += 1;
    }
    let is_over = parallel::map(&indexed, |rel| fs::metadata(join(&[root, rel])).is_ok_and(|meta| meta.len() > MAX_BYTES));
    let too_large = indexed.into_iter().zip(is_over).filter(|(_, over)| *over).map(|(rel, _)| rel).collect();
    let mut types: Vec<(String, usize)> = counts.into_iter().filter(|(_, (_, text))| *text).map(|(ext, (n, _))| (ext, n)).collect();
    types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| locale_compare(&a.0, &b.0)));
    (types, too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_is_read_into_the_commit_and_the_changed_paths() {
        let out = "# branch.oid abc\0# branch.head main\x001 .M N... 100644 100644 100644 a b src/a b.rs\0? target/x.log\0? src/target/x.rs\0? n.md\0u UU N... 1 2 3 4 h1 h2 h3 both.rs\0";
        let expected = State { head: "abc".into(), dirty: vec!["src/a b.rs".into(), "both.rs".into()] };
        assert_eq!(state(out), (expected, vec!["src/target/x.rs".into(), "n.md".into()]));
    }

    #[test]
    fn an_untracked_folder_is_given_as_its_files_and_a_scratch_folder_not_at_all() {
        let env = Env::from_process();
        let dir = join(&[&env.temp_dir(), &format!("kit-q-state-{}", std::process::id())]);
        for path in ["new/a b.rs", "new/deep/[x].md", "new/skip.log", "target/x.rs", "tracked.rs", ".gitignore"] {
            let file = join(&[&dir, path]);
            fs::create_dir_all(crate::ctx::dirname(&file)).unwrap();
            fs::write(&file, if path == ".gitignore" { "*.log\n" } else { "x" }).unwrap();
        }
        let git = |args: &[&str]| output_text(&dir, args, &env).unwrap();
        git(&["init", "-q"]);
        git(&["add", "tracked.rs", ".gitignore"]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"]);
        fs::write(join(&[&dir, "tracked.rs"]), "yy").unwrap();
        let found = state_of(&dir, &env).unwrap();
        assert_eq!((found.head.as_str(), found.dirty), (git(&["rev-parse", "HEAD"]).trim(), ["tracked.rs", "new/a b.rs", "new/deep/[x].md"].map(String::from).to_vec()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_item_of_a_work_store_is_told_from_a_file_beside_it() {
        assert!(is_store_item(".ai/tickets/A-1.md") && is_store_item("sub/.ai/notes/N.md"));
        assert!(!is_store_item(".ai/SESSION.md") && !is_store_item(".ai/tickets/archive/A-1.md") && !is_store_item("x.ai/tickets/a.md"));
    }

    #[test]
    fn a_changed_ignore_file_lists_everything_again() {
        let roots = [Root { dir: ".".into(), prefix: String::new() }];
        let with = |dirty: &[&str]| State { head: "h".into(), dirty: dirty.iter().map(|path| path.to_string()).collect() };
        let ask = |before: State, now: State| changed(&roots, &HashMap::from([(String::new(), before)]), &[(String::new(), now)], &Env::default());
        assert_eq!(ask(with(&["a"]), with(&["b"])).unwrap(), HashSet::from(["a".to_string(), "b".to_string()]));
        assert_eq!(ask(with(&[]), with(&["x/.gitignore"])), None);
        assert!(ask(with(&[".gitignore"]), with(&[".gitignore"])).is_some());
    }
}
