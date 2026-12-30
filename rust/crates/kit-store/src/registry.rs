//! The machine-local project registry: project name to repo path, the central data root and the unbounded store
//! (hooks/lib/registry.mjs). A read answers an empty registry on any error; a write is best-effort.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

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
    /// The file is there but could not be read or parsed. Nothing records over it: the JavaScript does, and loses every
    /// project's entry.
    pub unreadable: bool,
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

/// The kit checkout the maintainer names (hooks/lib/vite-dev.mjs).
pub fn kit_repo(env: &Env) -> Option<String> {
    let recorded = || read_registry(&registry_path(env)).kit_repo.as_str().map(str::to_string);
    env.non_empty("CLAUDE_KIT_REPO").map(str::to_string).or_else(recorded).filter(|repo| !repo.is_empty())
}

pub fn read_registry(path: &str) -> Registry {
    let (parsed, missing) = match std::fs::read(path) {
        Ok(bytes) => (serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok().filter(|v| !v.is_null()), false),
        Err(e) => (None, e.kind() == std::io::ErrorKind::NotFound),
    };
    let Some(r) = parsed else {
        return Registry { fallback: true, unreadable: !missing, ..Registry::default() };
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
        unreadable: false,
    }
}

/// Writes through a temporary file and a rename, so no reader sees a half-written registry.
pub fn write_registry(path: &str, reg: &Registry) -> std::io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    // A linked registry stays linked: the file it leads to is the one replaced.
    let target = jspath::realpath(path).unwrap_or_else(|| path.to_string());
    if let Some(parent) = Path::new(&target).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(&reg.to_value())?;
    let temp = format!("{target}.{}.{}.tmp", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed));
    let written = std::fs::write(&temp, format!("{body}\n")).and_then(|()| std::fs::rename(&temp, &target));
    if written.is_err() {
        // Only the temporary file this call made; the failure to report is the write's.
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Can a project name be one folder under the data root: no separator, not `.` or `..`.
pub fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':'])
}

/// A refusal naming the command that does the change on purpose; the command is left out when a name or path in it could
/// be read by a shell as more than text.
fn with_command(line: String, set_command: &str, arguments: &str, values: &[&str]) -> String {
    let safe = values.iter().all(|v| !v.contains(['"', '$', '`', '&', '|', ';', '<', '>', '%', '!', '\n', '\r']));
    if safe {
        format!("{line} on purpose: node \"{set_command}\" {arguments}")
    } else {
        format!("{line} on purpose, run registry-set.mjs with the values typed by hand")
    }
}

/// One project's `.ai` store directory, or an empty string when it has none. The one holding a config.yml wins,
/// preferring the repo's.
pub fn project_ai_dir(name: &str, reg: &Registry) -> String {
    let repo_ai = reg.project(name).map(|repo| join(&[repo, ".ai"]));
    let central_ai = reg.data_root().filter(|_| is_plain_name(name)).map(|root| join(&[root, "projects", name]));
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
            let line = format!("registry: this repo's .ai leads to data repo {given} but the registry names {known}; nothing recorded. To change it");
            return Some(with_command(line, set_command, &format!("data-root \"{given}\""), &[given]));
        }
    }
    let known = reg.project(name)?;
    (!same_dir(known, repo_root) && jspath::realpath(known).is_some()).then(|| {
        let line = format!("registry: project {name} is recorded at {known} and this repo is {repo_root}; nothing recorded. To move it");
        let plain = name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
        let values: &[&str] = if plain { &[repo_root] } else { &["\""] };
        with_command(line, set_command, &format!("project {name} \"{repo_root}\""), values)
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
    if !is_plain_name(name) {
        return Some(format!("registry: project name {name} is not one folder name; nothing recorded"));
    }
    let mut reg = read_registry(registry);
    if reg.unreadable {
        return Some(format!("registry: {registry} cannot be read or parsed; nothing recorded over it"));
    }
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
    if reg.unreadable || reg.unbounded.as_ref().and_then(Value::as_str) == Some(ai_dir) {
        return;
    }
    reg.unbounded = Some(ai_dir.into());
    let _ = write_registry(registry, &reg);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(String);

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let temp = std::env::temp_dir().to_string_lossy().into_owned();
            let dir = join(&[&temp, &format!("kit-store-registry-{name}-{}", std::process::id())]);
            std::fs::create_dir_all(&dir).unwrap();
            Fixture(dir)
        }

        fn path(&self, name: &str) -> String {
            join(&[&self.0, name])
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn record<'a>(registry: &'a str, name: &'a str, repo_root: &'a str) -> Record<'a> {
        Record { registry, name, repo_root, data_root: None, set_command: "set.mjs" }
    }

    #[test]
    fn a_half_written_registry_is_never_written_over() {
        let dir = Fixture::new("broken");
        let file = dir.path("registry.json");
        let broken = "{\"projects\": {\"kept\": \"/a\"";
        std::fs::write(&file, broken).unwrap();
        let env = Env::from_pairs([(REGISTRY_ENV, file.as_str())]);
        assert!(read_registry(&file).unreadable);
        assert!(record_project(&record(&file, "new", &dir.0), &env).is_some());
        record_unbounded(&file, "/u/.ai");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
    }

    #[test]
    fn a_missing_registry_is_created_whole_and_leaves_no_temporary_file() {
        let dir = Fixture::new("fresh");
        let file = dir.path("registry.json");
        let env = Env::from_pairs([(REGISTRY_ENV, file.as_str())]);
        assert!(!read_registry(&file).unreadable);
        assert_eq!(record_project(&record(&file, "new", &dir.0), &env), None);
        record_unbounded(&file, "/u/.ai");
        let reg = read_registry(&file);
        assert_eq!(reg.project("new"), Some(dir.0.as_str()));
        assert_eq!(reg.unbounded(), Some("/u/.ai"));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn a_recorded_project_never_moves_while_its_path_exists() {
        let dir = Fixture::new("conflict");
        let (file, first, second) = (dir.path("registry.json"), dir.path("first"), dir.path("second"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let env = Env::from_pairs([(REGISTRY_ENV, file.as_str())]);
        assert_eq!(record_project(&record(&file, "p", &first), &env), None);
        let refusal = record_project(&record(&file, "p", &second), &env).unwrap();
        assert!(refusal.starts_with("registry: project p is recorded at "));
        assert_eq!(read_registry(&file).project("p"), Some(first.as_str()));
    }
}
