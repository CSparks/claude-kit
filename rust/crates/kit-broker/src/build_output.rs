//! Is a path build output a tool wrote, not source a hand wrote? (hooks/lib/build-output.mjs, KIT-T1160)
//!
//! A path below `root` is output when git does not track it and either an ancestor folder strictly below `root` holds
//! a build-tree marker the caller vouches for, in a folder with no tracked file, or git ignores it and the caller
//! counts that.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use regex::Regex;
use serde_json::Value;

use crate::path_relative::relative;

const CACHE: &str = "CMakeCache.txt";
const NINJA: &str = "build.ninja";
const BUILD_ID: &str = "BUILD_ID";
const COMMANDS: &str = "compile_commands.json";
const NEXT_MANIFEST: &str = "build-manifest.json";
const MARKERS: [&str; 4] = [CACHE, NINJA, BUILD_ID, COMMANDS];
/// Only git's own "did not match" answer proves a path is not tracked.
const UNMATCHED: &str = "did not match any file";

static MARKER_WORDS: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let source = r"(?i)(?:^|[^A-Za-z0-9_.-])(?:CMakeCache\.txt|build\.ninja|compile_commands\.json|BUILD_ID|build-manifest\.json)(?![A-Za-z0-9_.-])";
    fancy_regex::Regex::new(source).expect("fixed pattern")
});
static IGNORE_FILES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.gitignore|info[\\/]exclude|core\.excludesfile").expect("fixed pattern"));
static NINJA_RULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mR)^(?:rule|build) ").expect("fixed pattern"));
static BUILD_ID_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+\r?\n?$").expect("fixed pattern"));

/// The command text names a build-tree marker file. A search the engine gives up on counts as naming one.
pub fn marker_mentioned(command: &str) -> bool {
    MARKER_WORDS.is_match(command).unwrap_or(true)
}

/// The command text names an ignore file.
pub fn ignore_edit_mentioned(command: &str) -> bool {
    IGNORE_FILES.is_match(command)
}

fn read(path: &str) -> Option<String> {
    Some(String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned())
}

fn resolved(base: &str, path: &str) -> String {
    jspath::resolve(Style::native(), base, &[path])
}

/// The path with its nearest existing ancestor in its real spelling.
fn real_path(abs: &str) -> String {
    let style = Style::native();
    let mut tail: Vec<String> = Vec::new();
    let mut head = abs.to_string();
    while !Path::new(&head).exists() && jspath::dirname(style, &head) != head {
        tail.insert(0, jspath::basename(style, &head).to_string());
        head = jspath::dirname(style, &head);
    }
    match jspath::realpath(&head) {
        Some(real) => {
            let mut parts = vec![real.as_str()];
            parts.extend(tail.iter().map(String::as_str));
            jspath::join(style, &parts)
        }
        None => abs.to_string(),
    }
}

/// `child` relative to `parent` when it is `parent` or lies under it, whichever way each is spelled.
fn under(parent: &str, child: &str) -> Option<String> {
    let style = Style::native();
    let rel = relative(style, &real_path(parent), &real_path(child));
    (rel.is_empty() || (!rel.starts_with("..") && !jspath::is_absolute(style, &rel))).then_some(rel)
}

fn same_path(a: &str, b: &str) -> bool {
    let normal = |p: &str| {
        let real = real_path(p);
        if cfg!(windows) { real.replace('\\', "/").to_lowercase() } else { real }
    };
    normal(a) == normal(b)
}

fn cache_value(text: &str, key: &str) -> String {
    let source = format!(r"(?mR)^{key}:[A-Z]+=([^\r\n\x{{2028}}\x{{2029}}]*)");
    let found = Regex::new(&source).ok().and_then(|re| re.captures(text).map(|c| jstext::trim(&c[1]).to_string()));
    found.unwrap_or_default()
}

pub struct JudgeOptions<'a> {
    /// Whether the marker at this repo-relative path may vouch for its tree.
    pub marker_stands: &'a dyn Fn(&str) -> bool,
    /// Whether a git-ignored path counts as output.
    pub ignored_stands: bool,
}

impl Default for JudgeOptions<'_> {
    fn default() -> Self {
        JudgeOptions { marker_stands: &|_| true, ignored_stands: true }
    }
}

pub struct BuildOutputJudge<'a> {
    root: String,
    top: String,
    options: JudgeOptions<'a>,
    env: &'a Env,
    verified: HashMap<String, bool>,
}

impl<'a> BuildOutputJudge<'a> {
    /// `root` is the absolute repo root.
    pub fn new(root: &str, options: JudgeOptions<'a>, env: &'a Env) -> Self {
        let top = real_path(&resolved(root, "."));
        BuildOutputJudge { root: root.to_string(), top, options, env, verified: HashMap::new() }
    }

    fn marker_path(&self, dir_rel: &str, name: &str) -> String {
        jspath::join(Style::native(), &[&self.top, dir_rel, name])
    }

    /// The marker's repo-relative path when it exists and the caller vouches for it.
    fn vouched(&self, dir_rel: &str, name: &str) -> Option<String> {
        let path = self.marker_path(dir_rel, name);
        let rel = jspath::join(Style::native(), &[dir_rel, name]).replace('\\', "/");
        (Path::new(&path).exists() && (self.options.marker_stands)(&rel)).then_some(path)
    }

    fn standing(&self, dir_rel: &str, name: &str) -> bool {
        let Some(path) = self.vouched(dir_rel, name) else { return false };
        let Some(text) = read(&path) else { return false };
        let dir = jspath::join(Style::native(), &[&self.top, dir_rel]);
        match name {
            CACHE => {
                let cache_dir = cache_value(&text, "CMAKE_CACHEFILE_DIR");
                let home = cache_value(&text, "CMAKE_HOME_DIRECTORY");
                !cache_dir.is_empty()
                    && !home.is_empty()
                    && same_path(&resolved(&self.root, &cache_dir), &dir)
                    && under(&self.top, &resolved(&self.root, &home)).is_some()
            }
            NINJA => {
                text.contains("ninja_required_version")
                    && NINJA_RULE.is_match(&text)
                    && (self.standing(dir_rel, CACHE) || self.standing(dir_rel, COMMANDS))
            }
            BUILD_ID => {
                BUILD_ID_LINE.is_match(&text)
                    && (jspath::basename(Style::native(), &dir).starts_with(".next") || self.next_manifest(dir_rel))
            }
            _ => self.compile_commands(&text, &dir),
        }
    }

    fn next_manifest(&self, dir_rel: &str) -> bool {
        let manifest = self.vouched(dir_rel, NEXT_MANIFEST).and_then(|path| read(&path));
        manifest.and_then(|text| serde_json::from_str::<Value>(&text).ok()).is_some_and(|v| v.is_object())
    }

    fn compile_commands(&self, text: &str, dir: &str) -> bool {
        let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(text) else { return false };
        !entries.is_empty()
            && entries.iter().all(|entry| {
                let directory = entry.get("directory").and_then(Value::as_str);
                entry.get("file").is_some_and(Value::is_string)
                    && directory.is_some_and(|d| under(&self.top, &resolved(dir, d)).is_some())
            })
    }

    fn tracked(&self, rel: &str) -> bool {
        let found = git_try(&["ls-files", "--error-unmatch", "--", rel], &self.top, self.env);
        found.ok || !found.out.to_lowercase().contains(UNMATCHED)
    }

    fn holds_tracked(&self, dir_rel: &str) -> bool {
        let found = git_try(&["ls-files", "--", dir_rel], &self.top, self.env);
        !jstext::trim(&found.out).is_empty()
    }

    fn verified_tree(&mut self, dir_rel: &str) -> bool {
        if let Some(&known) = self.verified.get(dir_rel) {
            return known;
        }
        let found = MARKERS.iter().any(|name| self.standing(dir_rel, name)) && !self.holds_tracked(dir_rel);
        self.verified.insert(dir_rel.to_string(), found);
        found
    }

    fn marked_ancestor(&mut self, rel: &str) -> bool {
        let style = Style::native();
        let mut up = jspath::dirname(style, rel);
        while up != "." {
            if self.verified_tree(&up) {
                return true;
            }
            up = jspath::dirname(style, &up);
        }
        false
    }

    /// `path` is absolute, or relative to the root.
    pub fn is_output(&mut self, path: &str) -> bool {
        let style = Style::native();
        let rel = relative(style, &self.top, &real_path(&resolved(&self.root, path)));
        if rel.is_empty() || rel.starts_with("..") || jspath::is_absolute(style, &rel) {
            return false;
        }
        if self.marked_ancestor(&rel) {
            return !self.tracked(&rel);
        }
        self.options.ignored_stands && git_try(&["check-ignore", "-q", "--", &rel], &self.top, self.env).ok
    }
}

#[cfg(test)]
#[path = "build_output_tests.rs"]
mod tests;
