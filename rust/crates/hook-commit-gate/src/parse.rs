//! What a command line commits: its adds, its pathspec and its message (hooks/lib/commit-files.mjs, commit-spec.mjs
//! and commit-message.mjs).

use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::hits::git_calls::{commit_call, GitCall};
use kit_shell::inert::shell_variables::{assigned_values, expand_variables, preceding_values};
use kit_shell::shell_segments::{blind_segments, segments, shell_args};
use regex::Regex;

const MAX_MESSAGE_BYTES: usize = 1 << 20;
const WHOLE_TREE: &str = ".";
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

fn add_pathspecs(args: &[String]) -> Vec<String> {
    let whole = || vec![WHOLE_TREE.to_string()];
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
    paths.into_iter().map(|t| if t.contains(['$', '`']) || t.contains("{}") { WHOLE_TREE.to_string() } else { t.clone() }).collect()
}

fn segment_adds(text: &str) -> Vec<String> {
    let words: Vec<String> = shell_args(text).iter().map(|w| ungrouped(w)).filter(|w| !w.is_empty()).collect();
    let Some(git_at) = words.iter().position(|w| base_name(w) == "git") else {
        return words.iter().filter(|w| SHELL_STRING.is_match(w) && GIT_WORD.is_match(w)).flat_map(|w| same_command_adds(w, "bash")).collect();
    };
    let mut at = git_at + 1;
    while at < words.len() && words[at].starts_with('-') {
        let word = words[at].as_str();
        if GIT_VALUE_OPTIONS.contains(&word) {
            at += 2;
        } else if GIT_FLAG_OPTIONS.contains(&word) || OPTION_WITH_VALUE.is_match(word) {
            at += 1;
        } else {
            // An option the walk cannot place: any add word after it counts as an add of the tree.
            let adds = words[git_at + 1..].iter().any(|w| w == "add" || w == "stage");
            return if adds { vec![WHOLE_TREE.to_string()] } else { Vec::new() };
        }
    }
    match words.get(at).map(String::as_str) {
        None => Vec::new(),
        Some(sub) if sub.starts_with(['$', '`', '(']) => vec![WHOLE_TREE.to_string()],
        Some("add" | "stage") => add_pathspecs(&words[at + 1..]),
        Some(_) => Vec::new(),
    }
}

fn unique(found: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in found {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// The pathspecs of every `git add` or `git stage` in the command; "." for the whole tree.
pub fn same_command_adds(command: &str, shell: &str) -> Vec<String> {
    let parts = segments(command, shell);
    if parts.ambiguous() {
        return unique(blind_segments(command).iter().flat_map(|seg| segment_adds(&seg.text)));
    }
    let values = assigned_values(&parts, shell);
    unique(parts.parts.iter().enumerate().flat_map(|(at, seg)| segment_adds(&expand_variables(&seg.text, values.get(at), shell))))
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

/// The files of `git status --porcelain -uall -- <paths>`: untracked directories file by file.
pub fn pathspec_files(root: &str, paths: &[String], env: &Env) -> Vec<String> {
    let mut args = vec!["-C", root, "status", "--porcelain", "-uall", "--"];
    args.extend(paths.iter().map(String::as_str));
    let listed = git_try(&args, root, env);
    if !listed.ok {
        return Vec::new();
    }
    unique(listed.out.lines().filter(|line| line.len() > 3).map(|line| {
        let path = line.get(3..).unwrap_or("");
        let path = path.rsplit(" -> ").next().unwrap_or(path);
        path.trim_matches('"').to_string()
    }))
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

pub fn message(command: &str, shell: &str, dir: &str, env: &Env) -> Message {
    let words = commit_words(command, shell, env);
    let none = || Message { path: String::new(), text: String::new(), unreadable: String::new() };
    match message_file(&words) {
        Some(None) => none(),
        Some(Some(file)) => {
            let path = resolve(Style::native(), dir, &[&msys_to_native(&file, env.is_windows(), &env.temp_dir())]);
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_MESSAGE_BYTES)]).into_owned();
                    Message { path, text, unreadable: String::new() }
                }
                Err(_) => Message { path, text: String::new(), unreadable: file },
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
