//! `builds --audit`: project settings that ask for more cores than the budget. The build runner cuts them when they run;
//! nothing here changes a file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kit_base::jspath::slashed;
use kit_store::registry::{read_registry, registry_path};
use regex::Regex;
use serde_json::Value;

use crate::record::join;

const SCRIPT_FILES: [&str; 3] = ["package.json", "justfile", "Makefile"];
const SCRIPT_DIRS: [&str; 5] = ["scripts", ".githooks", ".husky", ".github/workflows", ".cargo"];
const SCRIPT_ENDS: [&str; 10] = ["sh", "ps1", "mjs", "js", "json", "yml", "yaml", "toml", "bat", "cmd"];
const SNIPPET_CHARS: usize = 90;

static BUILD_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(cargo|nextest|ndk)\b").expect("fixed pattern"));
static JOBS_ARG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)(?:-j\s?|--jobs[ =])(\d+)\b").expect("fixed pattern"));
static CONFIG_JOBS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*jobs\s*[:=]\s*(\d+)").expect("fixed pattern"));

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    found.sort();
    found
}

/// The registered projects and the folders beside them that hold a build or a store.
fn projects(registry: &str) -> Vec<PathBuf> {
    let registered: Vec<PathBuf> = read_registry(registry).projects.values().filter_map(Value::as_str).map(|root| PathBuf::from(join(&[root]))).collect();
    let beside = registered.iter().filter_map(|root| root.parent()).flat_map(entries);
    let mut known = Vec::new();
    let mut found = Vec::new();
    for root in registered.iter().cloned().chain(beside) {
        let key = slashed(&root.to_string_lossy()).trim_end_matches('/').to_lowercase();
        let is_built = [".cargo", "Cargo.toml", ".ai/config.yml"].iter().any(|name| root.join(name).exists());
        if is_built && !known.contains(&key) {
            known.push(key);
            found.push(root);
        }
    }
    found
}

/// The lines of `file` that ask for more than `budget`; `is_settings` for a file whose `jobs` key is one.
fn over(project: &str, file: &Path, budget: i64, is_settings: bool) -> Vec<String> {
    let text = fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let jobs = |line: &str| {
        let keyed = CONFIG_JOBS.captures(line).filter(|_| is_settings);
        let found = keyed.or_else(|| JOBS_ARG.captures(line).filter(|_| BUILD_LINE.is_match(line)))?;
        found[1].parse::<i64>().ok().filter(|jobs| *jobs > budget)
    };
    let shown = |(at, line): (usize, &str)| Some(format!("  {project}  jobs {}  {}:{}  {}", jobs(line)?, file.display(), at + 1, line.trim().chars().take(SNIPPET_CHARS).collect::<String>()));
    text.lines().enumerate().filter_map(shown).collect()
}

fn audit(root: &Path, budget: i64) -> Vec<String> {
    let project = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let settings = [root.join(".cargo").join("config.toml"), root.join(".ai").join("config.yml")];
    let is_script = |file: &PathBuf| file.is_file() && file.extension().is_some_and(|end| SCRIPT_ENDS.iter().any(|known| end.eq_ignore_ascii_case(known)));
    let in_folders = SCRIPT_DIRS.iter().flat_map(|dir| entries(&root.join(dir))).filter(is_script);
    let scripts = SCRIPT_FILES.iter().map(|name| root.join(name)).chain(in_folders).filter(|file| !settings.contains(file));
    let keyed = settings.iter().flat_map(|file| over(&project, file, budget, true)).collect::<Vec<_>>();
    keyed.into_iter().chain(scripts.flat_map(|file| over(&project, &file, budget, false))).collect()
}

pub fn text(budget: i64, env: &kit_base::Env) -> String {
    let found: Vec<String> = projects(&registry_path(env)).iter().flat_map(|root| audit(root, budget)).collect();
    if found.is_empty() {
        return "settings over the budget: none".to_string();
    }
    format!("settings over the budget (clamped when they run, never edited):\n{}", found.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_setting_and_a_script_line_over_the_budget_are_named() {
        let folder = Folder::new("audit");
        let root = Path::new(&folder.0).join("game");
        fs::create_dir_all(root.join(".cargo")).unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(root.join(".cargo/config.toml"), "[build]\njobs = 24\n").unwrap();
        fs::write(root.join("scripts/a.sh"), "cargo test -j 4\ncargo test --jobs=20\nmake -j 40\n").unwrap();
        let registry = folder.0.clone() + "/registry.json";
        fs::write(&registry, serde_json::json!({ "projects": { "game": slashed(&root.to_string_lossy()) } }).to_string()).unwrap();
        let said = text(14, &kit_base::Env::from_pairs([("CLAUDE_KIT_REGISTRY", registry.as_str())]));
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 3, "{said}");
        assert!(lines[1].contains("jobs 24") && lines[1].ends_with("config.toml:2  jobs = 24"), "{said}");
        assert!(lines[2].contains("jobs 20") && lines[2].ends_with("a.sh:2  cargo test --jobs=20"), "{said}");
    }
}
