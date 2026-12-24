//! Framework-scoped contracts (hooks/lib/frameworks.mjs): one markdown file per framework in the kit's `frameworks/`,
//! shown only in the repos that use it. A broken or missing doc costs its section, never the session.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use regex::Regex;

use super::framework_first::framework_first_section;
use super::lessons::lessons_section;
use crate::js::{self, pattern};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Framework {
    pub name: Option<String>,
    pub title: Option<String>,
    pub submodule: Option<String>,
    pub cargo: Option<String>,
    pub lessons: Option<String>,
    pub crates: Option<String>,
    pub conformance: Option<String>,
    pub paths: Vec<String>,
    pub body: String,
}

const SCALAR_KEYS: [&str; 7] = ["name", "title", "submodule", "cargo", "lessons", "crates", "conformance"];
static SCALARS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    SCALAR_KEYS.iter().map(|key| (*key, js::regex(&format!(r"(?m)^\s*{key}:\s*([^\n\r\x{{2028}}\x{{2029}}]+)")))).collect()
});
const OPENING: &str = "---\n";
const CLOSING: &str = "\n---\n";

fn unquoted(value: &str) -> String {
    let value = jstext::trim(value);
    let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
    value.strip_suffix(['"', '\'']).unwrap_or(value).to_string()
}

fn scalar(frontmatter: &str, key: &str) -> Option<String> {
    let (_, found_at) = SCALARS.iter().find(|(name, _)| *name == key)?;
    found_at.captures(frontmatter).map(|found| unquoted(&found[1]))
}

fn list(frontmatter: &str, key: &str) -> Vec<String> {
    let Some(at) = frontmatter.find(&format!("{key}:")) else { return Vec::new() };
    let item = pattern!(r"^\s+-\s+([^\n\r\x{2028}\x{2029}]+)\z");
    frontmatter[at..].split('\n').skip(1).map_while(|line| item.captures(line).map(|found| unquoted(&found[1]))).collect()
}

/// The doc's `detect` rules and its contract body; None without frontmatter.
pub fn parse_framework(text: &str) -> Option<Framework> {
    let rest = text.strip_prefix(OPENING)?;
    let end = rest.find(CLOSING)?;
    let frontmatter = &rest[..end];
    let body = &rest[end + CLOSING.len()..];
    let name = scalar(frontmatter, "name");
    Some(Framework {
        title: scalar(frontmatter, "title").filter(|t| !t.is_empty()).or_else(|| name.clone()),
        name,
        submodule: scalar(frontmatter, "submodule"),
        cargo: scalar(frontmatter, "cargo"),
        lessons: scalar(frontmatter, "lessons"),
        crates: scalar(frontmatter, "crates"),
        conformance: scalar(frontmatter, "conformance"),
        paths: list(frontmatter, "paths"),
        body: jstext::trim(body).to_string(),
    })
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn file_holds(path: &str, needle: &str) -> bool {
    std::fs::read(path).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
}

/// True when `root` shows any one signal of the framework: a path, a submodule or a Cargo dependency.
pub fn used_by(root: &str, framework: &Framework) -> bool {
    if framework.paths.iter().any(|rel| Path::new(&join(&[root, rel])).exists()) {
        return true;
    }
    let signals = [(&framework.submodule, ".gitmodules"), (&framework.cargo, "Cargo.toml")];
    signals.iter().any(|(needle, file)| needle.as_deref().filter(|n| !n.is_empty()).is_some_and(|n| file_holds(&join(&[root, file]), n)))
}

/// Every framework contract in `dir` (the kit's `frameworks/`), in name order.
pub fn load_frameworks(dir: &str) -> Vec<Framework> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|f| f.ends_with(".md")).collect();
    files.sort_by(|a, b| jstext::cmp_utf16(a, b));
    files
        .iter()
        .filter_map(|file| std::fs::read(join(&[dir, file])).ok())
        .filter_map(|bytes| parse_framework(&String::from_utf8_lossy(&bytes)))
        .collect()
}

/// Every framework contract binding in `root`, in name order.
pub fn frameworks_for(root: &str, dir: &str) -> Vec<Framework> {
    if root.is_empty() {
        return Vec::new();
    }
    load_frameworks(dir).into_iter().filter(|framework| used_by(root, framework)).collect()
}

/// The orientation section, or an empty string when this repo uses no known framework.
pub fn framework_section(root: &str, dir: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for framework in frameworks_for(root, dir) {
        out.extend(framework_first_section(root, &framework));
        let title = framework.title.as_deref().unwrap_or("null");
        out.push(format!("--- FRAMEWORK CONTRACT: {title} (BINDING here — this repo uses it) ---"));
        out.push(framework.body.clone());
        out.push(String::new());
        out.extend(lessons_section(root, &framework));
    }
    out.join("\n")
}
