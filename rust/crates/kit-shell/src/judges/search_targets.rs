//! What a grep-family search is pointed at, for the retrieval gate (hooks/lib/search-targets.mjs).
//!
//! A short-flag bundle whose last letter takes a value (`-nA 3`) consumes the next word; an attached value (`-nA3`) does
//! not. A path is a file or a directory by its entry on disk, by its extension when it does not exist. One named file is
//! a targeted look; a directory, a glob or a mix is discovery.

use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::local_files;
use regex::Regex;

use super::pattern;
use super::store_search::{has_glob, unquote};

static VALUE_FLAG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        "^(?:-[A-Za-z]*[ABCmgtTjdO]|--(?:include|exclude|exclude-dir|exclude-from|glob|iglob|type|type-not|type-add|max-count|max-depth|",
        "max-columns|max-filesize|context|after-context|before-context|threads|ignore-file|colors|color|sort|sortr|pre|pre-glob|",
        "encoding|engine|path-separator|context-separator|field-match-separator|dfa-size-limit|regex-size-limit|binary-files|devices|directories|label))$"
    ))
});
static PATTERN_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-[A-Za-z]*[ef]|--regexp|--file)$"));
static FILE_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[A-Za-z0-9]{1,6}$"));
static RECURSIVE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^-[A-Za-z]*[rR][A-Za-z]*$|^--(?:dereference-)?recursive$|^--directories=recurse$"));
static UNDER_DIRECTORY: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\\/][^\\/.][^\\/]*$"));

/// The path operands of a search: flags, flag values and the pattern dropped. With `git`, `args` follow `git grep` and
/// the tokens after `--` are the pathspecs.
pub fn search_paths<S: AsRef<str>>(args: &[S], git: bool) -> Vec<String> {
    if let Some(dashes) = args.iter().position(|a| a.as_ref() == "--").filter(|_| git) {
        return args[dashes + 1..].iter().map(|a| unquote(a.as_ref()).to_string()).collect();
    }
    let mut positionals = Vec::new();
    let mut pattern_by_flag = false;
    let mut flags_ended = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_ref();
        if !flags_ended && a == "--" {
            flags_ended = true;
        } else if flags_ended || !a.starts_with('-') || a == "-" {
            positionals.push(unquote(a).to_string());
        } else if PATTERN_FLAG.is_match(a) {
            pattern_by_flag = true;
            i += 1;
        } else if VALUE_FLAG.is_match(a) {
            i += 1;
        }
        i += 1;
    }
    if !pattern_by_flag && !positionals.is_empty() {
        positionals.remove(0);
    }
    positionals
}

pub fn is_concrete_file(path: &str, cwd: &str) -> bool {
    if has_glob(path) || path.ends_with(['\\', '/']) {
        return false;
    }
    let full = resolve(Style::native(), cwd, &[path]);
    if local_files::exists(&full) { !local_files::is_dir(&full) } else { FILE_NAME.is_match(path) }
}

/// True when there is at least one path and every one is a concrete file.
pub fn targets_only_files<S: AsRef<str>>(paths: &[S], cwd: &str) -> bool {
    !paths.is_empty() && paths.iter().all(|p| is_concrete_file(p.as_ref(), cwd))
}

/// A grep that does not recurse reads each path it names as a file: one with an extension, or one with no extension
/// under a directory; a bare word is no path.
pub fn grep_targets_only_files<S: AsRef<str>, T: AsRef<str>>(paths: &[S], args: &[T], cwd: &str) -> bool {
    if args.iter().any(|a| RECURSIVE.is_match(a.as_ref())) {
        return targets_only_files(paths, cwd);
    }
    !paths.is_empty()
        && paths.iter().map(AsRef::as_ref).all(|p| is_concrete_file(p, cwd) || (UNDER_DIRECTORY.is_match(p) && !has_glob(p)))
}
