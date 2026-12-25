//! What a command line commits: its adds, its pathspec and its message (hooks/lib/commit-files.mjs, commit-spec.mjs
//! and commit-message.mjs).

use std::io::Read;
use std::sync::LazyLock;

use kit_base::exec::{git_try, GitOutcome};
use kit_base::jspath::{is_absolute, realpath, relative, resolve, slashed, Style};
use kit_base::local_path::is_local;
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::folder_moves::{enters_directory, folders_per_segment, git_folders};
use kit_shell::hits::git_calls::{commit_call, GitCall};
use kit_shell::inert::shell_variables::{assigned_values, expand_variables, preceding_values};
use kit_shell::shell_segments::{blind_segments, segments, shell_args};
use kit_store::frameworks::turn_writes::repo_relative;
use regex::Regex;

const MAX_MESSAGE_BYTES: u64 = 1 << 20;
/// The whole tree as a path from the root, and as git writes it from any folder.
pub const WHOLE_TREE: &str = ".";
pub const EVERYTHING: &str = ":/";
const GIT_VALUE_OPTIONS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"];
const GIT_FLAG_OPTIONS: &[&str] = &[
    "-p", "-P", "--paginate", "--no-pager", "--bare", "--no-replace-objects", "--literal-pathspecs", "--glob-pathspecs",
    "--noglob-pathspecs", "--icase-pathspecs", "--no-optional-locks", "--no-lazy-fetch", "--no-advice", "--exec-path",
];
/// Options of `git commit` whose next word is their value.
const VALUE_OPTIONS: &[&str] = &[
    "-m", "-F", "-t", "-c", "-C", "--message", "--file", "--template", "--author", "--date", "--cleanup", "--fixup",
    "--squash", "--reuse-message", "--reedit-message", "--trailer", "--pathspec-from-file",
];

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static OPTION_WITH_VALUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--[\w-]+="));
static SHELL_STRING: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\s;&|]"));
static GIT_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bgit\b"));

fn base_name(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or("");
    let cut = name.len().saturating_sub(".exe".len());
    if name.to_ascii_lowercase().ends_with(".exe") { name[..cut].to_string() } else { name.to_string() }
}

/// The word without the `(`, `$(` or backtick before a command and the brackets after its last word.
fn ungrouped(word: &str) -> String {
    if word == "{}" {
        return word.to_string();
    }
    let mut word = word;
    while let Some(rest) = ["$(", "(", "{"].iter().find_map(|open| word.strip_prefix(open)).or_else(|| word.strip_prefix('`').filter(|r| r.starts_with("git"))) {
        word = rest;
    }
    word.trim_end_matches([')', '}']).to_string()
}

/// One path a `git add` or `git stage` names, and the folder it is read in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Add {
    pub dir: String,
    /// [`EVERYTHING`] for an add of the whole tree, wherever it runs.
    pub path: String,
}

/// `path`, typed in `dir`, as `root` names it: "." for the root itself, and for a path that is not under it.
pub fn from_root(root: &str, dir: &str, path: &str, env: &Env) -> String {
    if path == EVERYTHING {
        return WHOLE_TREE.to_string();
    }
    // git's own `:(magic)` forms.
    if path.starts_with(':') {
        return path.to_string();
    }
    let style = Style::native();
    // The root is a real path, so the folder is compared as one too.
    let real = realpath(dir).unwrap_or_else(|| dir.to_string());
    let full = resolve(style, &real, &[&msys_to_native(path, env.is_windows(), &env.temp_dir())]);
    let mut below = slashed(&relative(style, root, &full));
    if below == ".." || below.starts_with("../") || is_absolute(style, &below) {
        below = repo_relative(&full, env);
    }
    if below.is_empty() { WHOLE_TREE.to_string() } else { below }
}

fn add_pathspecs(args: &[String]) -> Vec<String> {
    let whole = || vec![EVERYTHING.to_string()];
    if args.iter().any(|t| t == "--pathspec-from-file" || t.starts_with("--pathspec-from-file=")) {
        return whole();
    }
    let paths: Vec<&String> = match args.iter().position(|t| t == "--") {
        Some(at) => args[at + 1..].iter().collect(),
        None => args.iter().filter(|t| !t.starts_with('-')).collect(),
    };
    if paths.is_empty() {
        return whole();
    }
    paths.into_iter().map(|t| if t.contains(['$', '`']) || t.contains("{}") { EVERYTHING.to_string() } else { t.clone() }).collect()
}

fn segment_adds(text: &str, dir: &str, env: &Env) -> Vec<Add> {
    let mut dir = dir.to_string();
    let words: Vec<String> = shell_args(text).iter().map(|w| ungrouped(w)).filter(|w| !w.is_empty()).collect();
    let Some(git_at) = words.iter().position(|w| base_name(w) == "git") else {
        let nested = words.iter().filter(|w| SHELL_STRING.is_match(w) && GIT_WORD.is_match(w));
        return nested.flat_map(|w| same_command_adds(w, "bash", &dir, env)).collect();
    };
    let mut at = git_at + 1;
    let mut found = Vec::new();
    while at < words.len() && words[at].starts_with('-') {
        let word = words[at].as_str();
        if word == "-C" {
            dir = resolve(Style::native(), &dir, &[&msys_to_native(words.get(at + 1).map_or("", String::as_str), env.is_windows(), &env.temp_dir())]);
        }
        if GIT_VALUE_OPTIONS.contains(&word) {
            at += 2;
        } else if GIT_FLAG_OPTIONS.contains(&word) || OPTION_WITH_VALUE.is_match(word) {
            at += 1;
        } else {
            // An option the walk cannot place: any add word after it counts as an add of the tree.
            if words[at + 1..].iter().any(|w| w == "add" || w == "stage") {
                found.push(EVERYTHING.to_string());
            }
            at = words.len();
        }
    }
    match words.get(at).map(String::as_str) {
        Some(sub) if sub.starts_with(['$', '`', '(']) => found.push(EVERYTHING.to_string()),
        Some("add" | "stage") => found.extend(add_pathspecs(&words[at + 1..])),
        _ => {}
    }
    found.into_iter().map(|path| Add { dir: dir.clone(), path }).collect()
}

fn unique<T: PartialEq>(found: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in found {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// What every `git add` or `git stage` in a command started in `start` names, in each folder it may run in.
pub fn same_command_adds(command: &str, shell: &str, start: &str, env: &Env) -> Vec<Add> {
    if !["add", "stage", "$", "`"].iter().any(|word| command.contains(word)) {
        return Vec::new();
    }
    let read = segments(command, shell);
    let texts: Vec<String> = if read.ambiguous() {
        Vec::new()
    } else {
        let values = assigned_values(&read, shell);
        read.parts.iter().enumerate().map(|(at, seg)| expand_variables(&seg.text, values.get(at), shell)).collect()
    };
    let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
    let folders = folders_per_segment(command, &parts, start, shell, env, &enters_directory);
    unique(parts.iter().zip(folders).enumerate().flat_map(|(at, (seg, folders))| {
        let text = texts.get(at).unwrap_or(&seg.text);
        git_folders(folders).into_iter().flat_map(|dir| segment_adds(text, &dir, env)).collect::<Vec<_>>()
    }))
}

/// What a `git commit` takes.
#[derive(Debug, PartialEq, Eq)]
pub enum Spec {
    Paths(Vec<String>),
    All,
    Staged,
    /// The words of the call were not read: the whole dirty tree.
    Tree,
}

pub fn commit_spec(call: &GitCall) -> Spec {
    if call.unparsed {
        return Spec::Tree;
    }
    let (mut paths, mut all) = (Vec::new(), false);
    let mut words = call.args.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if word == "--" {
            paths.extend(words.by_ref().cloned());
            break;
        }
        if word == "-a" || word == "--all" {
            all = true;
        } else if word.starts_with("--") {
            if VALUE_OPTIONS.contains(&word) {
                words.next();
            }
        } else if word.starts_with('-') {
            all = all || word.contains('a');
            if word.ends_with(['m', 'F', 't', 'c', 'C']) {
                words.next();
            }
        } else {
            paths.push(word.to_string());
        }
    }
    match (paths.is_empty(), all) {
        (false, _) => Spec::Paths(paths),
        (true, true) => Spec::All,
        (true, false) => Spec::Staged,
    }
}

/// The changed files under `paths`, untracked directories file by file, or folder by folder where git fails at that;
/// else what git said. `ask` runs git at the repo's root.
pub fn pathspec_files(paths: &[String], ask: &dyn Fn(&[&str]) -> GitOutcome) -> Result<Vec<String>, String> {
    let status = |options: &[&str]| {
        let mut args = [&["status", "--porcelain"], options, &["--"]].concat();
        args.extend(paths.iter().map(String::as_str));
        ask(&args)
    };
    let mut listed = status(&["-uall"]);
    if !listed.ok {
        listed = status(&[]);
    }
    if !listed.ok {
        return Err(listed.out);
    }
    Ok(unique(listed.out.lines().filter(|line| line.len() > 3).map(|line| {
        let path = line.get(3..).unwrap_or("");
        let path = path.rsplit(" -> ").next().unwrap_or(path);
        path.trim_matches('"').to_string()
    })))
}

/// The words after `commit`, variables the command assigned before it replaced.
fn commit_words(command: &str, shell: &str, env: &Env) -> Vec<String> {
    let parts = segments(command, shell);
    let home = if parts.ambiguous() { None } else { parts.parts.iter().position(|seg| commit_call(&seg.text, shell, "", env).is_some()) };
    let text = match home {
        Some(at) => expand_variables(&parts.parts[at].text, preceding_values(&parts, shell).get(at), shell),
        None => command.to_string(),
    };
    commit_call(&text, shell, "", env).map(|call| call.args).unwrap_or_default()
}

/// The `-F` file of a commit: `None` for no file, `Some(None)` for standard input.
fn message_file(words: &[String]) -> Option<Option<String>> {
    let named = |value: &str| if value == "-" { None } else { Some(value.to_string()) };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if word == "--" {
            return None;
        }
        if let Some(value) = word.strip_prefix("--file=") {
            return Some(named(value));
        }
        if word == "--file" {
            return words.next().filter(|v| !v.is_empty()).map(|v| named(v));
        }
        if word.starts_with("--") {
            if VALUE_OPTIONS.contains(&word) {
                words.next();
            }
        } else if let Some(cluster) = word.strip_prefix('-').filter(|c| !c.is_empty()) {
            let before = cluster.find('F').map(|at| &cluster[..at]);
            if let Some(before) = before.filter(|b| !b.contains(['m', 't', 'c', 'C'])) {
                let joined = &cluster[before.len() + 1..];
                let value = if joined.is_empty() { words.next().map(String::as_str).unwrap_or("") } else { joined };
                return (!value.is_empty()).then(|| named(value));
            }
            if cluster.ends_with(['m', 't', 'c', 'C']) {
                words.next();
            }
        }
    }
    None
}

/// The commit whose message a commit keeps: the one `-C` and friends name, HEAD for a bare `--amend`.
fn kept_revision(words: &[String]) -> Option<String> {
    let (mut amend, mut rev) = (false, String::new());
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if word == "--" {
            break;
        }
        if word == "--amend" {
            amend = true;
        } else if word == "--message" || word == "--file" || word.starts_with("--message=") || word.starts_with("--file=") {
            return None;
        } else if let Some(rest) = word.strip_prefix("--reuse-message").or_else(|| word.strip_prefix("--reedit-message")) {
            rev = rest.strip_prefix('=').map(str::to_string).or_else(|| words.next().cloned()).unwrap_or_default();
        } else if word.starts_with("--") {
            if VALUE_OPTIONS.contains(&word) {
                words.next();
            }
        } else if let Some(cluster) = word.strip_prefix('-') {
            let Some(at) = cluster.find(['m', 'F', 'c', 'C', 't']) else { continue };
            let letter = &cluster[at..at + 1];
            if letter == "m" || letter == "F" {
                return None;
            }
            let joined = &cluster[at + 1..];
            let value = if joined.is_empty() { words.next().cloned().unwrap_or_default() } else { joined.to_string() };
            if letter != "t" {
                rev = value;
            }
        }
    }
    if rev.is_empty() && amend {
        rev = "HEAD".to_string();
    }
    (!rev.is_empty() && !rev.starts_with('-')).then_some(rev)
}

/// The message of a commit that its command text does not carry.
pub struct Message {
    /// The `-F` file as an absolute path, empty for none or standard input.
    pub path: String,
    /// The file's or the kept commit's text.
    pub text: String,
    /// The `-F` path as the command wrote it, when it could not be read.
    pub unreadable: String,
}

/// The first [`MAX_MESSAGE_BYTES`] of a file on this machine.
fn start_of(path: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let file = is_local(path, Style::native()).then(|| std::fs::File::open(path).ok()).flatten()?;
    file.take(MAX_MESSAGE_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn message(command: &str, shell: &str, dir: &str, env: &Env) -> Message {
    let words = commit_words(command, shell, env);
    let none = || Message { path: String::new(), text: String::new(), unreadable: String::new() };
    match message_file(&words) {
        Some(None) => none(),
        Some(Some(file)) => {
            let path = resolve(Style::native(), dir, &[&msys_to_native(&file, env.is_windows(), &env.temp_dir())]);
            match start_of(&path) {
                Some(text) => Message { path, text, unreadable: String::new() },
                None => Message { path, text: String::new(), unreadable: file },
            }
        }
        None => {
            let text = kept_revision(&words).map(|rev| git_try(&["-C", dir, "log", "-1", "--format=%B", &rev, "--"], dir, env));
            Message { text: text.filter(|found| found.ok).map(|found| found.out).unwrap_or_default(), ..none() }
        }
    }
}

#[cfg(test)]
mod tests;
