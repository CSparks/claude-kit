//! Readers for a project's `.ai/` configuration (hooks/lib/config.mjs): a tolerant line scan of the YAML subset, where
//! a missing or malformed file gives the documented default.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::{jstext, local_files};

use crate::js::{self, pattern, DOT};

/// The repo's `.ai/<name>` as Node reads it, or None.
pub(crate) fn read_ai(root: &str, name: &str) -> Option<String> {
    read_ai_checked(root, name).ok().flatten()
}

/// `read_ai` for a gate: `Ok(None)` only when there is no such file, an error when one is there and cannot be read.
pub(crate) fn read_ai_checked(root: &str, name: &str) -> std::io::Result<Option<String>> {
    match local_files::read(&jspath::join(Style::native(), &[root, ".ai", name])) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A list of regex sources compiled case-insensitively; a bad pattern is skipped.
pub fn compile_signals(patterns: &[String]) -> Vec<fancy_regex::Regex> {
    // fancy-regex cannot turn Unicode off for one group, so the ASCII word boundary is spelled out as lookarounds.
    const BOUNDARY: &str = "(?:(?<![0-9A-Za-z_])(?=[0-9A-Za-z_])|(?<=[0-9A-Za-z_])(?![0-9A-Za-z_]))";
    // Compiled once per source: a resident process reads the same list on every stop.
    static COMPILED: LazyLock<Mutex<HashMap<String, Option<fancy_regex::Regex>>>> = LazyLock::new(Mutex::default);
    let compile = |p: &String| {
        let mut compiled = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
        let new = || fancy_regex::Regex::new(&format!("(?i){}", js::translate(p).replace(r"(?-u:\b)", BOUNDARY))).ok();
        compiled.entry(p.clone()).or_insert_with(new).clone()
    };
    patterns.iter().filter_map(compile).collect()
}

#[derive(Debug)]
pub struct CaptureConfig {
    pub enabled: bool,
    pub mode: String,
    pub signals: Vec<fancy_regex::Regex>,
}

/// The `capture:` block of `.ai/config.yml`.
pub fn load_capture_config(root: &str, default_signals: &[String]) -> CaptureConfig {
    let mut out = CaptureConfig { enabled: true, mode: "block-once".into(), signals: compile_signals(default_signals) };
    let Some(text) = read_ai(root, "config.yml") else {
        return out;
    };
    let block = pattern!(r"(?m)^capture:[ \t]*\n((?:[ \t]+[^\n\r\x{2028}\x{2029}]*\n?)*)");
    let Some(body) = block.captures(&text).and_then(|c| c.get(1)) else {
        return out;
    };
    let body = body.as_str();
    if pattern!(r"(?m)^\s*enabled:\s*false\b").is_match(body) {
        out.enabled = false;
    }
    if let Some(mode) = pattern!(r#"(?m)^\s*mode:\s*["']?([a-z-]+)"#).captures(body) {
        out.mode = mode[1].to_string();
    }
    let signals = pattern!(r"(?m)^\s*signals:[ \t]*\n((?:\s*-\s*[^\n\r\x{2028}\x{2029}]*\n?)+)");
    if let Some(found) = signals.captures(body) {
        let item = pattern!(r#"(?mR)^\s*-\s*["']?([^\r\n]+?)["']?\s*$"#);
        let list: Vec<String> = item.captures_iter(&found[1]).map(|c| c[1].to_string()).collect();
        if !list.is_empty() {
            out.signals = compile_signals(&list);
        }
    }
    out
}

/// The repo-relative folder of retired code the legacy-freeze gate protects; empty when absent, absolute or outside.
pub fn legacy_dir(root: &str) -> String {
    let re = pattern!(r#"(?m)^legacy_dir:[ \t]*["']?([^"'#\r\n]*?)["']?[ \t]*(?:#[^\n\r\x{2028}\x{2029}]*)?\r?$"#);
    let Some(text) = read_ai(root, "config.yml") else {
        return String::new();
    };
    let Some(found) = re.captures(&text) else {
        return String::new();
    };
    let slashed = jstext::trim(&found[1]).replace('\\', "/");
    let dir = slashed.strip_prefix("./").unwrap_or(&slashed).trim_end_matches('/');
    let absolute = pattern!(r"^(?:[A-Za-z]:|/)").is_match(dir);
    if absolute || dir.split('/').any(|part| part == "..") {
        String::new()
    } else {
        dir.to_string()
    }
}

/// `closed_paths` (hooks/lib/config.mjs): the files, folders or globs, relative to the repo root, that clean-room work
/// never reads. Written inline (`[a, b]`) or as a `- item` block.
pub fn closed_paths(root: &str) -> Vec<String> {
    let Some(text) = read_ai(root, "config.yml") else {
        return Vec::new();
    };
    let text = text.replace('\r', "");
    let comment = pattern!(r"\s+#.*$");
    let bare = |s: &str| unquote(comment.replace(s, "").trim()).to_string();
    if let Some(inline) = pattern!(r"(?m)^closed_paths:[ \t]*\[([^\]]*)\]").captures(&text) {
        return inline[1].split(',').map(bare).filter(|s| !s.is_empty()).collect();
    }
    let block = pattern!(r"(?m)^closed_paths:[ \t]*(?:#.*)?\n((?:[ \t]*(?:-[ \t].*|#.*)(?:\n|$))*)").captures(&text);
    let item = pattern!(r"(?m)^[ \t]*-[ \t]+(.+)$");
    block.map_or_else(Vec::new, |block| item.captures_iter(&block[1]).map(|c| bare(&c[1])).filter(|s| !s.is_empty()).collect())
}

/// The files or folders that draw a part whose look the decision `id` fixes.
pub struct FixedLook {
    pub id: String,
    pub paths: Vec<String>,
}

/// `fixed_looks` (hooks/lib/config.mjs): a block of `- <decision id>: path, path`, relative to the repo root.
pub fn fixed_looks(root: &str) -> Vec<FixedLook> {
    let Some(text) = read_ai(root, "config.yml") else {
        return Vec::new();
    };
    let text = text.replace('\r', "");
    let block = pattern!(r"(?m)^fixed_looks:[ \t]*(?:#.*)?\n((?:[ \t]*(?:-[ \t].*|#.*)(?:\n|$))*)").captures(&text);
    let item = pattern!(r"(?m)^[ \t]*-[ \t]+([A-Z]+-D[0-9]+):[ \t]+([^#\n]+)");
    let look = |c: regex::Captures| FixedLook {
        id: c[1].to_string(),
        paths: c[2].split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect(),
    };
    block.map_or_else(Vec::new, |block| item.captures_iter(&block[1]).map(look).collect())
}

/// `replace(/^["']|["']$/g, '')`: at most one quote from each end.
pub(crate) fn unquote(text: &str) -> &str {
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

/// Extra repos, relative to the repo root, whose working-tree state a resume also shows. A network or device path is
/// refused: the list is repo content, and reading it would reach another machine.
pub fn watch_repos(root: &str) -> Vec<String> {
    let text = read_ai(root, "config.yml").unwrap_or_default();
    let local = |s: &String| {
        !s.is_empty() && !s.contains("://") && (!s.starts_with(['/', '\\']) || is_local(s, Style::native()))
    };
    pattern!(r"watch_repos:[ \t]*\[([^\]]*)\]").captures(&text).map_or_else(Vec::new, |found| {
        found[1].split(',').map(|s| unquote(jstext::trim(s)).to_string()).filter(local).collect()
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lineage {
    pub name: String,
    pub role: String,
    pub note: String,
    pub url: String,
    pub path: String,
}

/// How this project relates to others, from `.ai/lineage.yml`.
pub fn read_lineage(root: &str) -> Vec<Lineage> {
    let Some(text) = read_ai(root, "lineage.yml") else {
        return Vec::new();
    };
    let start = pattern!(&format!(r#"^[ \t]*-[ \t]+name:[ \t]*["']?({DOT}+?)["']?[ \t]*$"#));
    let pair = pattern!(&format!(r#"^[ \t]+([a-z]+):[ \t]*["']?({DOT}*?)["']?[ \t]*$"#));
    let mut items: Vec<Lineage> = Vec::new();
    for line in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        if let Some(found) = start.captures(line) {
            items.push(Lineage { name: jstext::trim(&found[1]).to_string(), ..Lineage::default() });
            continue;
        }
        let (Some(current), Some(kv)) = (items.last_mut(), pair.captures(line)) else {
            continue;
        };
        let field = match &kv[1] {
            "name" => &mut current.name,
            "role" => &mut current.role,
            "note" => &mut current.note,
            "url" => &mut current.url,
            "path" => &mut current.path,
            _ => continue,
        };
        *field = jstext::trim(&kv[2]).to_string();
    }
    items
}

/// The project's UAT resolution: `required` or `none`; `required` on any miss.
pub fn uat_default(root: &str) -> String {
    let re = pattern!(r"(?m)^uat:[ \t]*\n(?:[ \t]+[^\n\r\x{2028}\x{2029}]*\n)*?[ \t]+default:[ \t]*(\w+)");
    read_ai(root, "config.yml").and_then(|text| re.captures(&text).map(|c| c[1].to_string())).unwrap_or_else(|| "required".into())
}
