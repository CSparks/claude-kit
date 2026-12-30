//! The routing table of captures (scripts/cap-routing.mjs): every registered project with the names that stand for it, and
//! which project a name or a text means.

use std::path::Path;

use kit_base::jstext;
use regex::Regex;

use crate::js::pattern;
use crate::questions::js::utf16_len;
use crate::registry::{project_ai_dirs, Registry};
use crate::tickets::id_utils::read_id_config;

const MIN_PREFIX_UNITS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub ai_dir: String,
    /// The id key (`KIT`), empty when the config has none.
    pub key: String,
    /// The lowercased name and key, each once.
    pub aliases: Vec<String>,
}

/// Empty for a broken registry, so routing degrades to the working directory alone.
pub fn project_table(registry: &Registry) -> Vec<Project> {
    project_ai_dirs(registry)
        .into_iter()
        .map(|(name, ai_dir)| {
            let key = read_id_config(Path::new(&ai_dir)).key;
            let mut aliases = vec![name.to_lowercase()];
            if !key.is_empty() && !aliases.contains(&key.to_lowercase()) {
                aliases.push(key.to_lowercase());
            }
            Project { name, ai_dir, key, aliases }
        })
        .collect()
}

/// The project a name stands for: its registry name, its id key, or a start of the name only one project has.
fn matched<'a>(table: impl Iterator<Item = &'a Project> + Clone, name: &str) -> Option<&'a Project> {
    let name = jstext::trim(name).to_lowercase();
    if name.is_empty() {
        return None;
    }
    table.clone().find(|project| project.aliases.contains(&name)).or_else(|| {
        let mut starting = table.filter(|project| project.name.to_lowercase().starts_with(&name));
        let first = starting.next().filter(|_| utf16_len(&name) >= MIN_PREFIX_UNITS);
        first.filter(|_| starting.next().is_none())
    })
}

pub fn match_project<'a>(table: &'a [Project], name: &str) -> Option<&'a Project> {
    matched(table.iter(), name)
}

/// A project other than `except` that the text names: after the word project, or by its name or key as a word.
pub fn named_in_text<'a>(table: &'a [Project], text: &str, except: &str) -> Option<&'a Project> {
    let others = table.iter().filter(|project| project.name != except);
    let marked = pattern!(r"(?i)\bproject[:\s]+([A-Za-z0-9_-]+)").captures(text).and_then(|found| matched(others.clone(), &found[1]));
    let is_said = |alias: &String| Regex::new(&format!(r"(?i)(?-u:\b){}(?-u:\b)", regex::escape(alias))).is_ok_and(|word| word.is_match(text));
    marked.or_else(|| others.clone().find(|project| project.aliases.iter().any(is_said)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> [Project; 3] {
        let project = |name: &str, key: &str| Project { name: name.into(), ai_dir: String::new(), key: key.into(), aliases: vec![name.to_lowercase(), key.to_lowercase()] };
        [project("Stiletto-2349", "STI"), project("roads", "RDG"), project("roadmap", "MAP")]
    }

    #[test]
    fn a_name_a_key_or_the_start_of_one_name_picks_a_project() {
        let table = table();
        let name = |text: &str| match_project(&table, text).map(|project| project.name.as_str());
        assert_eq!((name("stil"), name(" rdg "), name("road"), name("st"), name("")), (Some("Stiletto-2349"), Some("roads"), None, None, None));
    }

    #[test]
    fn a_text_names_another_project_by_a_whole_word() {
        let table = table();
        let name = |text: &str| named_in_text(&table, text, "roads").map(|project| project.name.as_str());
        assert_eq!((name("the MAP is wrong"), name("maps and roads"), name("Project: stil breaks")), (Some("roadmap"), None, Some("Stiletto-2349")));
    }
}
