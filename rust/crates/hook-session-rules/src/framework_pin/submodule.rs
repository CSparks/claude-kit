//! Where a consumer keeps a framework's submodule, and whether a broker owns its tree (framework-pin/submodule.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::exec::GIT_LIMIT_MS;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_broker::slots::subtree::live_tree_holder;
use kit_store::frameworks::frameworks::Framework;
use regex::Regex;
use serde_json::Value;

use crate::framework_drift::safe_git::contained;
use crate::git_answer::{ask, Answer};
use crate::JS_SPACE;

fn pattern(text: String) -> Regex {
    Regex::new(&text).expect("a fixed pattern")
}

static SECTION: LazyLock<Regex> = LazyLock::new(|| pattern(format!(r#"\[submodule[{JS_SPACE}]+"([^"]+)"\]([^\[]*)"#)));
static PATH_LINE: LazyLock<Regex> = LazyLock::new(|| setting("path"));
static URL_LINE: LazyLock<Regex> = LazyLock::new(|| setting("url"));
static GITLINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"^160000 commit ([0-9a-f]{40})\t".to_string()));

fn setting(name: &str) -> Regex {
    pattern(format!(r"(?:^|[\n\r\x{{2028}}\x{{2029}}])[{JS_SPACE}]*{name}[{JS_SPACE}]*=[{JS_SPACE}]*([^\n\r\x{{2028}}\x{{2029}}]+)"))
}

fn declared_paths(root: &str, needle: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[root, ".gitmodules"])) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    SECTION
        .captures_iter(&text)
        .filter_map(|section| {
            let body = section.get(2).map_or("", |m| m.as_str());
            let value = |line: &Regex| line.captures(body).map(|found| jstext::trim(&found[1]).to_string()).unwrap_or_default();
            let (path, url) = (value(&PATH_LINE), value(&URL_LINE));
            let named = [&section[1], path.as_str(), url.as_str()].iter().any(|s| s.contains(needle));
            (!path.is_empty() && named).then_some(path)
        })
        .collect()
}

/// The submodule's repo-relative `/` path, when `root` carries it as a checkout.
pub fn submodule_path(root: &str, framework: &Framework) -> Option<String> {
    let name = framework.submodule.as_deref().filter(|n| !n.is_empty())?;
    let mut candidates = declared_paths(root, name);
    candidates.push(name.to_string());
    let checkout = |p: &String| contained(root, p).is_some_and(|dir| Path::new(&jspath::join(Style::native(), &[&dir, ".git"])).exists());
    candidates.into_iter().find(checkout).map(|p| p.replace('\\', "/"))
}

/// The sha the superproject's HEAD records for the submodule, read as "" when none. Starts one git.
pub fn gitlink_of(root: &str, path: &str, env: &Env) -> Answer {
    match ask(&["--no-optional-locks", "ls-tree", "HEAD", "--", path], root, env, GIT_LIMIT_MS) {
        Answer::Read(listed) => Answer::Read(GITLINK.captures(&listed).map_or(String::new(), |found| found[1].to_string())),
        silent => silent,
    }
}

/// The live broker lock record on the submodule's tree (default target folder only).
pub fn broker_holds(root: &str, name: &str) -> Option<Value> {
    live_tree_holder(&jspath::join(Style::native(), &[root, "target"]), name)
}
