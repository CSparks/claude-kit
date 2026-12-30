//! The state git reports of each root: the commit, and the paths that differ from it. It is stored in the index, and the next
//! run looks again at the paths of both states and at what moved between their commits.

use std::collections::{HashMap, HashSet};

use kit_base::Env;
use serde_json::{json, Map, Value};

use super::git::output_text;
use super::source::{is_scratch, Root, UNTRACKED};

const GIT_IGNORE: &str = ".gitignore";
/// Submodules are roots of their own, so the repo around them skips them.
const STATUS: [&str; 7] = ["status", "--porcelain=v2", "--branch", "-unormal", "-z", "--no-renames", "--ignore-submodules=all"];
const COMMIT_HEADER: &str = "# branch.oid ";
/// How many fields stand before the path of a changed and of an unmerged entry.
const CHANGED_FIELDS: usize = 8;
const UNMERGED_FIELDS: usize = 10;

/// The commit of a root and its paths that differ from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub head: String,
    pub dirty: Vec<String>,
}

/// The state without its untracked paths, and those beside it; one that ends in a slash is a whole folder.
fn read(out: &str) -> (State, Vec<String>) {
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
    let (mut found, untracked) = read(&output_text(dir, &STATUS, env)?);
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

/// `states` with each of `paths` (as the index names them) among the paths that differ, so the next run looks at it again.
pub fn looked_at_again(states: &[(String, State)], paths: &[String]) -> Vec<(String, State)> {
    let mut out = states.to_vec();
    for path in paths {
        let holder = out.iter_mut().filter(|(prefix, _)| path.starts_with(prefix.as_str())).max_by_key(|(prefix, _)| prefix.len());
        if let Some((prefix, state)) = holder {
            let rel = &path[prefix.len()..];
            if !state.dirty.iter().any(|dirty| dirty == rel) {
                state.dirty.push(rel.to_string());
            }
        }
    }
    out
}

pub fn to_json(states: &[(String, State)]) -> Value {
    let entry = |(prefix, state): &(String, State)| (prefix.clone(), json!({ "head": state.head, "dirty": state.dirty }));
    Value::Object(states.iter().map(entry).collect::<Map<_, _>>())
}

pub fn from_json(value: &Value) -> HashMap<String, State> {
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::ctx::{dirname, join};

    fn with(dirty: &[&str]) -> State {
        State { head: "h".into(), dirty: dirty.iter().map(|path| path.to_string()).collect() }
    }

    #[test]
    fn a_status_is_read_into_the_commit_and_the_changed_paths() {
        let out = "# branch.oid abc\0# branch.head main\x001 .M N... 100644 100644 100644 a b src/a b.rs\0? target/x.log\0? src/target/x.rs\0? n.md\0u UU N... 1 2 3 4 h1 h2 h3 both.rs\0";
        let expected = State { head: "abc".into(), dirty: vec!["src/a b.rs".into(), "both.rs".into()] };
        assert_eq!(read(out), (expected, vec!["src/target/x.rs".into(), "n.md".into()]));
    }

    #[test]
    fn an_untracked_folder_is_given_as_its_files_and_a_scratch_folder_not_at_all() {
        let env = Env::from_process();
        let dir = join(&[&env.temp_dir(), &format!("kit-q-state-{}", std::process::id())]);
        for path in ["new/a b.rs", "new/deep/[x].md", "new/skip.log", "target/x.rs", "tracked.rs", ".gitignore"] {
            let file = join(&[&dir, path]);
            fs::create_dir_all(dirname(&file)).unwrap();
            fs::write(&file, if path == ".gitignore" { "*.log\n" } else { "x" }).unwrap();
        }
        assert!(std::process::Command::new("git").args(["init", "-q", &dir]).status().unwrap().success());
        let git = |args: &[&str]| output_text(&dir, args, &env).unwrap();
        git(&["add", "tracked.rs", ".gitignore"]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"]);
        fs::write(join(&[&dir, "tracked.rs"]), "yy").unwrap();
        let found = state_of(&dir, &env).unwrap();
        assert_eq!((found.head.as_str(), found.dirty), (git(&["rev-parse", "HEAD"]).trim(), ["tracked.rs", "new/a b.rs", "new/deep/[x].md"].map(String::from).to_vec()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_changed_ignore_file_lists_everything_again() {
        let roots = [Root { dir: ".".into(), prefix: String::new() }];
        let ask = |before: State, now: State| changed(&roots, &HashMap::from([(String::new(), before)]), &[(String::new(), now)], &Env::default());
        assert_eq!(ask(with(&["a"]), with(&["b"])).unwrap(), HashSet::from(["a".to_string(), "b".to_string()]));
        assert_eq!(ask(with(&[]), with(&["x/.gitignore"])), None);
        assert!(ask(with(&[".gitignore"]), with(&[".gitignore"])).is_some());
    }

    #[test]
    fn a_path_to_look_at_again_is_kept_with_the_root_that_holds_it() {
        let now = [(String::new(), with(&["a"])), ("sub/".to_string(), with(&[]))];
        let again = looked_at_again(&now, &["a".to_string(), "b".to_string(), "sub/c".to_string()]);
        assert_eq!(again, [(String::new(), with(&["a", "b"])), ("sub/".to_string(), with(&["c"]))]);
    }
}
