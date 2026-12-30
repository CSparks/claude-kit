//! Whose store a capture goes into: the project `--project` names, else the one a leading `name:` names, else the nearest store
//! above the caller's folder. A text that names another project than the nearest one is told, never moved.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_store::command::{Call, Stop};
use kit_store::frameworks::cap_routing::{match_project, named_in_text, project_table, Project};
use kit_store::js::regex;
use kit_store::registry::Registry;
use kit_store::unbounded::{no_store_message, resolve_store_root};

use crate::args::Typed;
use crate::{join, refuse};

pub struct Target {
    pub ai: String,
    pub name: String,
    /// Another project the text names.
    pub also: Option<Project>,
    /// The words of the item, without the name in front.
    pub words: Vec<String>,
}

impl Target {
    pub fn also_names(&self) -> String {
        let Some(other) = &self.also else { return String::new() };
        let key = if other.key.is_empty() { String::new() } else { format!(" ({})", other.key) };
        format!("also names {}{key}", other.name)
    }

    /// The end of a receipt whose store is in doubt.
    pub fn mark(&self) -> String {
        if self.also.is_some() { format!(" [{}]", self.also_names()) } else { String::new() }
    }
}

/// The name in front of the text, as `name:` alone or run into the first word, and the words without it.
fn prefix(words: &[String]) -> Option<(String, Vec<String>)> {
    let (head, rest) = words.split_first()?;
    let found = regex(r"^([A-Za-z0-9_-]+):\s*(\S[\s\S]*)?$").captures(head)?;
    let after = found.get(2).map(|text| text.as_str().to_string());
    Some((found[1].to_string(), after.into_iter().chain(rest.iter().cloned()).collect()))
}

fn list(table: &[Project], key: impl Fn(&str) -> String) -> String {
    let one = |project: &Project| if project.key.is_empty() { project.name.clone() } else { format!("{} ({})", project.name, key(&project.key)) };
    table.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn nearest(call: &Call, table: &[Project], words: &[String]) -> Result<Target, Stop> {
    let Some(root) = resolve_store_root(&call.cwd, &call.env) else {
        let known = list(table, str::to_lowercase);
        let hint = if known.is_empty() {
            "cap: the project registry is empty — run init-project.mjs in the target repo first.".to_string()
        } else {
            format!("cap: pass --project <name>. Registered: {known}")
        };
        let Stop::Ended { code, said } = refuse(no_store_message(&call.cwd, &call.env)) else { return Err(Stop::HandOver) };
        return Err(Stop::Ended { code, said: format!("{hint}\n{said}") });
    };
    let ai = join(&[&root, ".ai"]);
    let full = |path: &str| jspath::resolve(Style::native(), &call.cwd, &[path]);
    let known = table.iter().find(|project| Path::new(&project.ai_dir).exists() && full(&project.ai_dir) == full(&ai));
    let name = known.map_or_else(|| jspath::basename(Style::native(), &root).to_string(), |project| project.name.clone());
    let also = named_in_text(table, &words.join(" "), &name).cloned();
    Ok(Target { ai, name, also, words: words.to_vec() })
}

pub fn of(call: &Call, registry: &Registry, typed: &Typed) -> Result<Target, Stop> {
    let table = project_table(registry);
    let in_front = prefix(&typed.words).and_then(|(name, words)| Some((match_project(&table, &name)?, words)));
    let (project, words) = match (&typed.project, in_front) {
        (Some(name), _) => match match_project(&table, name) {
            Some(project) => (project, typed.words.clone()),
            None => {
                let known = Some(list(&table, str::to_string)).filter(|known| !known.is_empty()).unwrap_or_else(|| "(registry empty)".to_string());
                return Err(refuse(format!("--project \"{name}\" matches no registered project. Known: {known}")));
            }
        },
        (None, Some(found)) => found,
        (None, None) => return nearest(call, &table, &typed.words),
    };
    if words.is_empty() {
        return Err(refuse("nothing to capture after the project target"));
    }
    Ok(Target { ai: project.ai_dir.clone(), name: project.name.clone(), also: None, words })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_front_stands_alone_or_runs_into_the_text() {
        let words = |list: &[&str]| list.iter().map(|word| (*word).to_string()).collect::<Vec<_>>();
        assert_eq!(prefix(&words(&["hod:", "roads", "x"])), Some(("hod".to_string(), words(&["roads", "x"]))));
        assert_eq!(prefix(&words(&["hod: roads\nare", "x"])), Some(("hod".to_string(), words(&["roads\nare", "x"]))));
        assert_eq!(prefix(&words(&["roads: are", "x"])).map(|(name, _)| name), Some("roads".to_string()));
        assert_eq!(prefix(&words(&["the hod: x"])), None);
    }
}
