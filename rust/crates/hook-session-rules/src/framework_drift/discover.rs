//! Every checkout of a framework on this machine: the submodule folder of each registered project, a registered project
//! that is the framework, and folders beside the projects named like it (framework-drift/discover.mjs). Reads folder
//! names and pointer files only.

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::frameworks::frameworks::Framework;
use kit_store::registry::Registry;
use regex::Regex;
use serde_json::Value;

use crate::JS_SPACE;

fn line_pattern(start: &str) -> Regex {
    let text = format!(r"(?m)(?:^|[\r\x{{2028}}\x{{2029}}]){start}[{JS_SPACE}]*([^\n\r\x{{2028}}\x{{2029}}]+?)[{JS_SPACE}]*(?:$|[\x{{2028}}\x{{2029}}])");
    Regex::new(&text).expect("a fixed pattern")
}

static GITMODULES_PATH: LazyLock<Regex> = LazyLock::new(|| line_pattern(&format!(r"[{JS_SPACE}]*path[{JS_SPACE}]*=")));
static GITDIR_LINE: LazyLock<Regex> = LazyLock::new(|| line_pattern("gitdir:"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub framework: String,
    pub path: String,
    /// A registered project or a real submodule of one: the only checkouts git runs in.
    pub registered: bool,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// `resolve(path)` with `/`, lower case. `path` is absolute.
fn normal(path: &str) -> String {
    jspath::normalize(Style::native(), path).replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The long, real form, so a Windows short name and the long name compare equal.
fn real_key(dir: &str) -> String {
    normal(&jspath::realpath(dir).unwrap_or_else(|| dir.to_string()))
}

fn child_dirs(dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by(|a, b| kit_base::jstext::cmp_utf16(a, b));
    names.iter().map(|name| join(&[dir, name])).collect()
}

fn read(path: &str) -> Option<String> {
    kit_base::local_files::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn gitdir_target(dot_git_file: &str, base: &str) -> Option<String> {
    let target = GITDIR_LINE.captures(&read(dot_git_file)?)?[1].to_string();
    let style = Style::native();
    Some(if jspath::is_absolute(style, &target) { target } else { jspath::resolve(style, base, &[&target]) })
}

/// The project's `.git` folder, or the target of its `gitdir:` file.
fn project_git_dir(project: &str) -> Option<String> {
    let dot_git = join(&[project, ".git"]);
    if kit_base::local_files::metadata(&dot_git).ok()?.is_dir() {
        return Some(dot_git);
    }
    gitdir_target(&dot_git, project)
}

/// `<project>/<name>` is listed in `.gitmodules` and its `.git` file points into the project's modules folder.
pub fn is_submodule_of(project: &str, name: &str) -> bool {
    let check = || -> Option<bool> {
        let modules_file = read(&join(&[project, ".gitmodules"]))?;
        let listed = GITMODULES_PATH.captures_iter(&modules_file).any(|found| {
            let path = found[1].replace('\\', "/");
            path.strip_prefix("./").unwrap_or(&path) == name
        });
        let git_dir = project_git_dir(project)?;
        let sub = join(&[project, name]);
        let pointed = real_key(&gitdir_target(&join(&[&sub, ".git"]), &sub)?);
        let modules = real_key(&join(&[&git_dir, "modules", name]));
        Some(listed && (pointed == modules || pointed.starts_with(&format!("{modules}/"))))
    };
    check().unwrap_or(false)
}

fn named_like(dir: &str, name: &str) -> bool {
    let base = jspath::basename(Style::native(), dir);
    base == name || base.strip_prefix(name).is_some_and(|rest| rest.starts_with('-'))
}

fn strings(values: &mut dyn Iterator<Item = &Value>) -> Vec<String> {
    values.filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

struct Census<'a> {
    excluded: &'a [String],
    seen: HashSet<String>,
    trusted: HashSet<String>,
    found: Vec<Checkout>,
}

impl Census<'_> {
    fn add(&mut self, framework: &Framework, dir: &str) {
        let spelled = normal(dir);
        if !Path::new(&join(&[dir, ".git"])).exists() || self.excluded.iter().any(|root| spelled.starts_with(root.as_str())) {
            return;
        }
        let key = real_key(dir);
        if !self.seen.insert(key.clone()) {
            return;
        }
        self.found.push(Checkout {
            framework: framework.name.clone().unwrap_or_default(),
            path: jspath::normalize(Style::native(), dir),
            registered: self.trusted.contains(&key),
        });
    }
}

/// One entry per real folder, in registry order.
pub fn framework_checkouts(frameworks: &[Framework], registry: &Registry, env: &Env) -> Vec<Checkout> {
    let projects: Vec<String> = strings(&mut registry.projects.values()).iter().map(|p| jspath::normalize(Style::native(), p)).collect();
    let excluded: Vec<String> = strings(&mut registry.excluded.iter()).iter().map(|p| normal(p)).collect();
    let temp = real_key(&env.temp_dir());
    let mut beside: Vec<String> = Vec::new();
    for project in &projects {
        let parent = jspath::dirname(Style::native(), project);
        if !beside.contains(&parent) {
            beside.push(parent);
        }
    }
    beside.retain(|parent| real_key(parent) != temp);
    let mut census = Census { excluded: &excluded, seen: HashSet::new(), trusted: HashSet::new(), found: Vec::new() };
    for framework in frameworks {
        let Some(name) = framework.submodule.as_deref().filter(|n| !n.is_empty()) else { continue };
        for project in &projects {
            census.trusted.insert(real_key(project));
            if is_submodule_of(project, name) {
                census.trusted.insert(real_key(&join(&[project, name])));
            }
        }
        for project in &projects {
            if jspath::basename(Style::native(), project) == name {
                census.add(framework, project);
            }
            census.add(framework, &join(&[project, name]));
        }
        for parent in &beside {
            for child in child_dirs(parent) {
                census.add(framework, &join(&[&child, name]));
                if named_like(&child, name) {
                    census.add(framework, &child);
                }
            }
        }
    }
    census.found
}

/// The registered checkouts that hold one of `written` (absolute paths, `/`, lower case), found without a look at any
/// project the session wrote nothing in.
pub fn registered_checkouts_of<'a>(frameworks: &[Framework], registry: &Registry, written: impl Iterator<Item = &'a String> + Clone) -> Vec<Checkout> {
    let holds = |dir: &str| {
        let prefix = format!("{}/", normal(dir));
        written.clone().any(|file| file.starts_with(&prefix))
    };
    let mut projects: Vec<String> = strings(&mut registry.projects.values()).iter().map(|p| jspath::normalize(Style::native(), p)).collect();
    projects.retain(|project| holds(project));
    let excluded: Vec<String> = strings(&mut registry.excluded.iter()).iter().map(|p| normal(p)).collect();
    let mut census = Census { excluded: &excluded, seen: HashSet::new(), trusted: projects.iter().map(|project| real_key(project)).collect(), found: Vec::new() };
    for framework in frameworks {
        let Some(name) = framework.submodule.as_deref().filter(|n| !n.is_empty()) else { continue };
        for project in &projects {
            if named_like(project, name) {
                census.add(framework, project);
            }
            let sub = join(&[project, name]);
            if holds(&sub) && is_submodule_of(project, name) {
                census.trusted.insert(real_key(&sub));
                census.add(framework, &sub);
            }
        }
    }
    census.found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two games with the framework as a submodule, a registered copy of it, an unregistered one and a plain project.
    #[test]
    fn the_checkouts_written_in_are_those_the_whole_census_finds() {
        let top = std::env::temp_dir().join(format!("kit-discover-{}", std::process::id()));
        let at = |rel: &str| top.join(rel).to_string_lossy().into_owned();
        let write = |rel: &str, text: &str| {
            std::fs::create_dir_all(top.join(rel).parent().unwrap()).unwrap();
            std::fs::write(top.join(rel), text).unwrap();
        };
        for game in ["one", "two"] {
            write(&format!("{game}/.gitmodules"), "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
            write(&format!("{game}/.git/modules/rapid-game/HEAD"), "ref: refs/heads/main\n");
            write(&format!("{game}/rapid-game/.git"), "gitdir: ../.git/modules/rapid-game\n");
        }
        for copy in ["rapid-game-old", "rapid-game-stray", "plain"] {
            write(&format!("{copy}/.git/HEAD"), "ref: refs/heads/main\n");
        }
        let mut registry = Registry::default();
        for name in ["one", "two", "rapid-game-old", "plain"] {
            registry.projects.insert(name.to_string(), Value::String(at(name)));
        }
        let framework = Framework { name: Some("rapid-game".into()), submodule: Some("rapid-game".into()), ..Framework::default() };
        let all = framework_checkouts(&[framework.clone()], &registry, &Env::from_process());
        let found = |files: &[&str]| {
            let written: Vec<String> = files.iter().map(|rel| normal(&at(rel))).collect();
            let inside = |checkout: &&Checkout| written.iter().any(|file| file.starts_with(&format!("{}/", normal(&checkout.path))));
            let expected: Vec<Checkout> = all.iter().filter(|c| c.registered).filter(inside).cloned().collect();
            assert_eq!(registered_checkouts_of(&[framework.clone()], &registry, written.iter()), expected, "{files:?}");
            expected.len()
        };
        assert_eq!(found(&["one/rapid-game/src/a.rs"]), 1);
        assert_eq!(found(&["one/rapid-game/src/a.rs", "two/rapid-game/b.rs", "rapid-game-old/c.rs"]), 3);
        assert_eq!(found(&["one/src/a.rs", "plain/a.rs", "rapid-game-stray/a.rs", "elsewhere/a.rs"]), 0);
        let _ = std::fs::remove_dir_all(&top);
    }
}
