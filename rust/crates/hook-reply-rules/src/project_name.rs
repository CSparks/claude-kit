//! The name a project is called to the maintainer, never its letter code (hooks/lib/project-name.mjs): the
//! `display_name` of its config, else its folder name made readable, else the README title that spells the same.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::registry::{read_registry, registry_path, Registry};

use crate::js::{pattern, squash, units_len};

const GENERIC: &[&str] =
    &["src", "app", "apps", "code", "repo", "repos", "project", "projects", "source", "main", "web", "lib", "packages", "crates", "server", "client"];
const README_FILES: &[&str] = &["README.md", "readme.md", "Readme.md"];
const TITLE_MAX: usize = 60;

/// One project to name. `root` is "" when it has none.
#[derive(Clone, Copy, Debug)]
pub struct Project<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub root: &'a str,
    pub ai_dir: &'a str,
}

/// Which file was read and in what state: its path, time of change and length.
type Identity = (String, SystemTime, u64);

static REGISTRY: Mutex<Option<(Identity, Arc<Registry>)>> = Mutex::new(None);

fn identity(path: &str) -> Option<Identity> {
    let meta = std::fs::metadata(path).ok()?;
    Some((path.to_string(), meta.modified().ok()?, meta.len()))
}

/// The machine's registry, read again only when its file changed. An unreadable or absent one is never held.
pub fn cached_registry(env: &Env) -> Arc<Registry> {
    let path = registry_path(env);
    let now = identity(&path);
    let mut held = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    if let (Some(now), Some((then, registry))) = (&now, held.as_ref()) {
        if now == then {
            return Arc::clone(registry);
        }
    }
    let registry = Arc::new(read_registry(&path));
    *held = now.filter(|_| !registry.fallback).map(|now| (now, Arc::clone(&registry)));
    registry
}

/// A short word with no vowel is an abbreviation ("llm").
fn capitalized(word: &str) -> String {
    if pattern!(r"(?i)^[b-df-hj-np-tv-xz]{3,5}$").is_match(word) {
        return word.to_uppercase();
    }
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().collect::<String>() + chars.as_str())
}

/// The folder name made readable.
pub fn readable_name(folder: &str) -> String {
    let words = folder.split(|c: char| c == '-' || c == '_' || jstext::is_space(c)).filter(|w| !w.is_empty());
    words.map(capitalized).collect::<Vec<_>>().join(" ")
}

fn absolute(path: &str) -> String {
    jspath::resolve(Style::native(), path, &[])
}

fn basename(path: &str) -> &str {
    jspath::basename(Style::native(), path)
}

fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

/// The nearest folder name on `path` that is not generic ("src", "app", ...). `path` is absolute.
pub fn meaningful_folder(path: &str) -> String {
    let mut current = absolute(path);
    for _ in 0..TITLE_MAX {
        let name = basename(&current);
        if !name.is_empty() && !GENERIC.contains(&name.to_lowercase().as_str()) {
            return name.to_string();
        }
        let parent = dirname(&current);
        if parent == current {
            return name.to_string();
        }
        current = parent;
    }
    basename(&current).to_string()
}

fn inside(path: &str, root: &str) -> bool {
    let (path, root) = (absolute(path).to_lowercase(), absolute(root).to_lowercase());
    let sep = Style::native().sep();
    let prefix = if root.ends_with(sep) { root.clone() } else { format!("{root}{sep}") };
    path == root || path.starts_with(&prefix)
}

/// The folder name a session in `cwd` is filed under: the registered project that holds it, else `meaningful_folder`.
pub fn project_name_for(cwd: &str, registry: &Registry) -> String {
    let mut hits: Vec<(&String, &str)> = registry
        .projects
        .iter()
        .filter_map(|(name, root)| root.as_str().map(|root| (name, root)))
        .filter(|(_, root)| !root.is_empty() && inside(cwd, root))
        .collect();
    hits.sort_by_key(|(_, root)| std::cmp::Reverse(units_len(root)));
    hits.first().map_or_else(|| meaningful_folder(cwd), |(name, _)| (*name).clone())
}

fn read_text(dir: &str, file: &str) -> Option<String> {
    let path = jspath::join(Style::native(), &[dir, file]);
    std::fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn readme_title(root: &str) -> String {
    let Some(file) = README_FILES.iter().find(|file| std::path::Path::new(&jspath::join(Style::native(), &[root, file])).exists()) else {
        return String::new();
    };
    let text = read_text(root, file).unwrap_or_default();
    let heading = pattern!(r"(?m)^#\s+([^\n\r\x{2028}\x{2029}]+)").captures(&text).map(|m| m[1].to_string()).unwrap_or_default();
    let title = pattern!(r"\s[-—–:|]\s").split(&heading).next().unwrap_or("");
    squash(&pattern!(r"[^\p{L}\p{N} '’\-]").replace_all(title, ""))
}

fn display_name_in(ai_dir: &str) -> String {
    let text = read_text(ai_dir, "config.yml").unwrap_or_default();
    let line = pattern!(r"(?m)^[ \t]*display_name:[ \t]*([^\n\r\x{2028}\x{2029}]+?)[ \t]*\r?$");
    let Some(found) = line.captures(&text) else {
        return String::new();
    };
    let value = pattern!(r"[ \t]+#[^\n\r]*$").replace(&found[1], "");
    let value = pattern!(r#"^["']|["']$"#).replace_all(&value, "");
    let value = pattern!(r#"\\(["\\])"#).replace_all(&value, "${1}");
    jstext::trim(&value).to_string()
}

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

pub fn proper_name(project: &Project) -> String {
    let explicit = display_name_in(project.ai_dir);
    if !explicit.is_empty() {
        return explicit;
    }
    let folder = if project.root.is_empty() { project.name.to_string() } else { meaningful_folder(project.root) };
    let title = if project.root.is_empty() { String::new() } else { readme_title(project.root) };
    let spelled_alike = !title.is_empty()
        && letters(&title) == letters(&folder)
        && title.chars().any(|c| c.is_ascii_uppercase())
        && title != title.to_uppercase()
        && units_len(&title) <= TITLE_MAX;
    if spelled_alike {
        title
    } else {
        readable_name(&folder)
    }
}

/// `(key, proper name)` in the order given, two projects of one name told apart by their parent folder.
pub fn proper_names(projects: &[Project]) -> Vec<(String, String)> {
    let names: Vec<(&Project, String)> = projects.iter().map(|p| (p, proper_name(p))).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, name) in &names {
        *counts.entry(name.to_lowercase()).or_default() += 1;
    }
    let told_apart = |(project, name): (&Project, String)| {
        let shared = counts[&name.to_lowercase()] > 1;
        let held = if project.root.is_empty() { project.ai_dir } else { project.root };
        let full = if shared { format!("{name} ({})", readable_name(basename(&dirname(held)))) } else { name };
        (project.key.to_string(), full)
    };
    names.into_iter().map(told_apart).collect()
}
