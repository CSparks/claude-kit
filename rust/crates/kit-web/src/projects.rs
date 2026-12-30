//! The projects of this machine: those the registry names and the notebooks of the data folder.

use std::collections::HashMap;
use std::path::Path;

use hook_reply_rules::project_name::{self, proper_names};
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::{local_files, Env};
use kit_store::cache::select::{select, Record};
use kit_store::js::DOT;
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::tickets::id_utils::read_id_config;
use kit_t::page::words;
use serde_json::{json, Value};

use crate::reply::{Fault, Reply};
use crate::title::pattern;
use crate::Web;

const OPEN: &str = "SELECT scope, COUNT(*) AS open, SUM(status = 'review') AS review FROM items \
                    WHERE store = 'tickets' AND archived = 0 AND status IN ('todo', 'doing', 'review') GROUP BY scope";
const LAST: &str = "SELECT items.scope AS scope, MAX(history.ts) AS ts FROM history JOIN items ON items.id = history.item_id GROUP BY items.scope";

pub struct Project {
    /// The letters its ids begin with: its name in an address and in the database.
    pub key: String,
    /// Its folder's name.
    pub name: String,
    /// The folder that holds its store; none for a notebook of the data folder, which only its own machine can change.
    pub root: Option<String>,
    pub ai_dir: String,
    /// What it is called when its settings name nothing.
    label: String,
}

impl Project {
    /// Reads the settings of each, so a request takes them from [`Web::projects`].
    pub fn all(env: &Env) -> Vec<Project> {
        let found = project_ai_dirs(&read_registry(&registry_path(env))).into_iter().map(|(name, ai_dir)| {
            let key = Some(read_id_config(Path::new(&ai_dir)).key).filter(|key| !key.is_empty()).unwrap_or_else(|| name.clone());
            let root = (jspath::basename(Style::native(), &ai_dir) == ".ai").then(|| jspath::dirname(Style::native(), &ai_dir));
            Project { key, name, root, ai_dir, label: String::new() }
        });
        let mut projects: Vec<Project> = found.collect();
        let labels = proper_names(&projects.iter().map(Project::named).collect::<Vec<_>>());
        for (project, (_, label)) in projects.iter_mut().zip(labels) {
            project.label = label;
        }
        projects
    }

    fn named(&self) -> project_name::Project<'_> {
        project_name::Project { key: &self.key, name: &self.name, root: self.root.as_deref().unwrap_or_default(), ai_dir: &self.ai_dir }
    }

    /// Its name with nothing beside it that tells two of one name apart.
    pub fn proper_name(&self) -> String {
        project_name::proper_name(&self.named())
    }

    /// The project of `all` that an address names, in any letter case.
    pub fn named_by<'a>(all: &'a [Project], key: &str) -> Result<&'a Project, Fault> {
        let wanted = key.to_lowercase();
        all.iter().find(|project| project.key.to_lowercase() == wanted).ok_or_else(|| Fault::missing(format!("unknown project '{key}'")))
    }

    /// The name its settings give it, read each time so that a change shows at once.
    pub fn display_name(&self) -> String {
        let text = local_files::read(&self.settings()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let line = pattern!(&format!(r"(?m)^[ \t]*display_name:[ \t]*({DOT}+?)[ \t]*\r?$"));
        line.captures(&text).map(|found| scalar(&found[1])).filter(|name| !name.is_empty()).unwrap_or_else(|| self.label.clone())
    }

    pub fn settings(&self) -> String {
        jspath::join(Style::native(), &[&self.ai_dir, "config.yml"])
    }

    /// The folder a write goes to.
    pub fn writable(&self) -> Result<&str, Fault> {
        let refusal = || Fault::new(409, "not_writable", format!("project '{}' has no local repo on this host — its store is not writable here", self.key));
        self.root.as_deref().ok_or_else(refusal)
    }
}

/// A one-line YAML value: in double quotes, in single quotes, or bare with a comment behind it.
fn scalar(raw: &str) -> String {
    let raw = trim(raw);
    if let Some(found) = pattern!(r#"^"((?:\\.|[^"\\])*)""#).captures(raw) {
        return pattern!(r#"\\(["\\])"#).replace_all(&found[1], "${1}").into_owned();
    }
    if let Some(found) = pattern!(r"^'((?:''|[^'])*)'").captures(raw) {
        return found[1].replace("''", "'");
    }
    trim(&pattern!(r"[ \t]+#[^\n\r]*$").replace(raw, "")).to_string()
}

fn by_scope(env: &Env, sql: &str) -> Result<HashMap<String, Record>, Fault> {
    let rows = select(env, sql, &[]).map_err(Fault::unread)?;
    Ok(rows.into_iter().filter_map(|row| Some((row.get("scope")?.as_str()?.to_string(), row))).collect())
}

pub fn list(web: &Web) -> Result<Reply, Fault> {
    let env = web.env();
    let (counts, last) = (by_scope(&env, OPEN)?, by_scope(&env, LAST)?);
    let of = |rows: &HashMap<String, Record>, key: &str, column: &str| rows.get(key).and_then(|row| row.get(column)).cloned();
    let row = |project: &Project| {
        let words = words(&project.ai_dir);
        json!({
            "key": project.key, "name": project.name, "displayName": project.display_name(),
            "openCount": of(&counts, &project.key, "open").unwrap_or(json!(0)), "reviewCount": of(&counts, &project.key, "review").unwrap_or(json!(0)),
            "lastActivity": of(&last, &project.key, "ts"), "types": words.types, "priorities": words.priorities,
        })
    };
    let data: Vec<Value> = web.projects().iter().map(row).collect();
    let count = data.len();
    Ok(Reply::data(data.into(), json!({ "count": count })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_read_as_it_was_written() {
        for (raw, name) in [(r#""a \"b\" \\ c" # x"#, r#"a "b" \ c"#), ("'it''s' ", "it's"), ("Plain name # x", "Plain name"), ("a#b", "a#b")] {
            assert_eq!(scalar(raw), name);
        }
    }
}
