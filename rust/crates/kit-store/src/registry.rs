//! The machine-local project registry: project name to repo path, the central data root and the unbounded store
//! (hooks/lib/registry.mjs). A read answers an empty registry on any error; a write is best-effort.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{Map, Value};

const REGISTRY_ENV: &str = "CLAUDE_KIT_REGISTRY";

/// The registry as `readRegistry` normalizes it. Fields keep the parsed JSON values, so a write puts back what was read.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    pub data_root: Value,
    pub unbounded: Option<Value>,
    pub user: Value,
    pub kit_repo: Value,
    pub projects: Map<String, Value>,
    pub excluded: Vec<Value>,
    pub trusted_scripts: Vec<Value>,
    /// The file could not be read: the JavaScript fallback object has no `unbounded` key, so one set later is written last.
    pub fallback: bool,
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty())
}

impl Registry {
    pub fn data_root(&self) -> Option<&str> {
        text(&self.data_root)
    }

    pub fn unbounded(&self) -> Option<&str> {
        self.unbounded.as_ref().and_then(text)
    }

    pub fn project(&self, name: &str) -> Option<&str> {
        self.projects.get(name).and_then(text)
    }

    fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("dataRoot".into(), self.data_root.clone());
        if let (false, Some(v)) = (self.fallback, &self.unbounded) {
            out.insert("unbounded".into(), v.clone());
        }
        out.insert("user".into(), self.user.clone());
        out.insert("kitRepo".into(), self.kit_repo.clone());
        out.insert("projects".into(), Value::Object(self.projects.clone()));
        out.insert("excluded".into(), Value::Array(self.excluded.clone()));
        out.insert("trustedScripts".into(), Value::Array(self.trusted_scripts.clone()));
        if let (true, Some(v)) = (self.fallback, &self.unbounded) {
            out.insert("unbounded".into(), v.clone());
        }
        Value::Object(out)
    }
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// `CLAUDE_KIT_REGISTRY`, else `<home>/.claude/claude-kit-projects.json`.
pub fn registry_path(env: &Env) -> String {
    match env.non_empty(REGISTRY_ENV) {
        Some(path) => path.to_string(),
        None => join(&[&env.home_dir(), ".claude", "claude-kit-projects.json"]),
    }
}

pub fn read_registry(path: &str) -> Registry {
    let parsed = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok())
        .filter(|v| !v.is_null());
    let Some(r) = parsed else {
        return Registry { fallback: true, ..Registry::default() };
    };
    let truthy = |key: &str| match r.get(key) {
        Some(Value::Bool(false)) | None => Value::Null,
        Some(Value::String(s)) if s.is_empty() => Value::Null,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Value::Null,
        Some(v) => v.clone(),
    };
    let list = |key: &str| r.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    Registry {
        data_root: truthy("dataRoot"),
        unbounded: Some(truthy("unbounded")),
        user: truthy("user"),
        kit_repo: truthy("kitRepo"),
        projects: r.get("projects").and_then(Value::as_object).cloned().unwrap_or_default(),
        excluded: list("excluded"),
        trusted_scripts: list("trustedScripts"),
        fallback: false,
    }
}

pub fn write_registry(path: &str, reg: &Registry) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(&reg.to_value())?;
    std::fs::write(path, format!("{body}\n"))
}

/// One project's `.ai` store directory, or an empty string when it has none. The one holding a config.yml wins,
/// preferring the repo's.
pub fn project_ai_dir(name: &str, reg: &Registry) -> String {
    let repo_ai = reg.project(name).map(|repo| join(&[repo, ".ai"]));
    let central_ai = reg.data_root().map(|root| join(&[root, "projects", name]));
    let has_config = |dir: &&String| Path::new(&join(&[dir, "config.yml"])).exists();
    if let Some(dir) = repo_ai.as_ref().filter(has_config) {
        return dir.clone();
    }
    if let Some(dir) = central_ai.as_ref().filter(has_config) {
        return dir.clone();
    }
    repo_ai.filter(|dir| Path::new(dir).exists()).unwrap_or_default()
}

/// `(name, ai_dir)` of every known project that has a store.
pub fn project_ai_dirs(reg: &Registry) -> Vec<(String, String)> {
    let mut names: Vec<String> = reg.projects.keys().cloned().collect();
    if let Some(data_root) = reg.data_root() {
        if let Ok(entries) = std::fs::read_dir(join(&[data_root, "projects"])) {
            let mut dirs: Vec<String> = entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            dirs.sort();
            for dir in dirs {
                if !names.contains(&dir) {
                    names.push(dir);
                }
            }
        }
    }
    names
        .into_iter()
        .filter_map(|name| {
            let dir = project_ai_dir(&name, reg);
            (!dir.is_empty()).then_some((name, dir))
        })
        .collect()
}

/// A checkout under the OS temp dir is a test fixture.
fn is_temp_checkout(repo_root: &str, temp: &str) -> bool {
    let (Some(temp), Some(root)) = (jspath::realpath(temp), jspath::realpath(repo_root)) else {
        return false;
    };
    let fold = |p: &str| if cfg!(windows) { p.to_lowercase() } else { p.to_string() };
    let (temp, root) = (fold(&temp), fold(&root));
    let prefix = format!("{}{}", temp.trim_end_matches(['/', '\\']), Style::native().sep());
    root.strip_prefix(&prefix).is_some_and(|rel| !rel.is_empty() && !rel.starts_with(".."))
}

fn same_dir(a: &str, b: &str) -> bool {
    jspath::realpath(a).is_some_and(|x| jspath::realpath(b) == Some(x))
}

/// True when `root` is a repo the maintainer listed with `registry-set.mjs trust-scripts`.
pub fn is_trusted_script_root(root: &str, reg: &Registry) -> bool {
    reg.trusted_scripts.iter().filter_map(Value::as_str).any(|p| same_dir(p, root))
}

/// The inputs of one `record_project` call.
pub struct Record<'a> {
    pub registry: &'a str,
    pub name: &'a str,
    pub repo_root: &'a str,
    pub data_root: Option<&'a str>,
    /// Path of the kit's `scripts/registry-set.mjs`, named in a refusal line.
    pub set_command: &'a str,
}

/// An existing data root is never replaced, and a recorded name never moves while its recorded path exists: repo
/// content reaches this, and the registry decides which `.ai` links are trusted.
fn conflict_with(reg: &Registry, record: &Record) -> Option<String> {
    let Record { name, repo_root, set_command, .. } = record;
    if let (Some(given), Some(known)) = (record.data_root.filter(|d| !d.is_empty()), reg.data_root()) {
        if !same_dir(given, known) {
            return Some(format!(
                "registry: this repo's .ai leads to data repo {given} but the registry names {known}; nothing recorded. To change it on purpose: node \"{set_command}\" data-root \"{given}\""
            ));
        }
    }
    let known = reg.project(name)?;
    (!same_dir(known, repo_root) && jspath::realpath(known).is_some()).then(|| {
        format!(
            "registry: project {name} is recorded at {known} and this repo is {repo_root}; nothing recorded. To move it on purpose: node \"{set_command}\" project {name} \"{repo_root}\""
        )
    })
}

/// Records a project; returns the refusal line the caller prints to stderr, if any.
pub fn record_project(record: &Record, env: &Env) -> Option<String> {
    let Record { registry, name, repo_root, .. } = *record;
    if name.is_empty() || repo_root.is_empty() {
        return None;
    }
    if env.non_empty(REGISTRY_ENV).is_none() && is_temp_checkout(repo_root, &env.temp_dir()) {
        return None;
    }
    let mut reg = read_registry(registry);
    if let Some(refusal) = conflict_with(&reg, record) {
        return Some(refusal);
    }
    let mut changed = false;
    if reg.projects.get(name).and_then(Value::as_str) != Some(repo_root) {
        reg.projects.insert(name.into(), repo_root.into());
        changed = true;
    }
    if let Some(data_root) = record.data_root.filter(|d| !d.is_empty()) {
        if reg.data_root.as_str() != Some(data_root) {
            reg.data_root = data_root.into();
            changed = true;
        }
    }
    if changed {
        // Best-effort: a registry that cannot be written never breaks a hook.
        let _ = write_registry(registry, &reg);
    }
    None
}

/// Pins the unbounded catch-all store's `.ai` path.
pub fn record_unbounded(registry: &str, ai_dir: &str) {
    if ai_dir.is_empty() {
        return;
    }
    let mut reg = read_registry(registry);
    if reg.unbounded.as_ref().and_then(Value::as_str) == Some(ai_dir) {
        return;
    }
    reg.unbounded = Some(ai_dir.into());
    let _ = write_registry(registry, &reg);
}
