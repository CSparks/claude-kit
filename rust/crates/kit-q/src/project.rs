//! The registered project a name stands for: its registry name, its id key, or a start of the name only one project has
//! (scripts/q-project.mjs, scripts/cap-routing.mjs).

use kit_base::jstext;
use kit_store::frameworks::cap_routing::{project_table, Project};

use crate::ctx::{exists, Ctx};
use crate::text::units;
use crate::Stop;

const MIN_PREFIX: usize = 3;
const NAMES_SHOWN: usize = 12;

fn find<'a>(table: &'a [Project], name: &str) -> Option<&'a Project> {
    let name = jstext::trim(name).to_lowercase();
    if name.is_empty() {
        return None;
    }
    table.iter().find(|project| project.aliases.contains(&name)).or_else(|| {
        let mut starting = table.iter().filter(|project| project.name.to_lowercase().starts_with(&name));
        let first = starting.next().filter(|_| units(&name) >= MIN_PREFIX);
        first.filter(|_| starting.next().is_none())
    })
}

fn unknown(name: &str, table: &[Project]) -> Stop {
    let mut names: Vec<&str> = table.iter().map(|project| project.name.as_str()).collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let more = names.len().saturating_sub(NAMES_SHOWN);
    names.truncate(NAMES_SHOWN);
    let known = match (names.is_empty(), more) {
        (true, _) => "none registered".to_string(),
        (_, 0) => names.join(", "),
        _ => format!("{}, +{more} more", names.join(", ")),
    };
    Stop::message(format!("unknown project '{name}' — registered: {known}."))
}

pub fn is_known(ctx: &Ctx, name: &str) -> bool {
    find(&project_table(&ctx.registry), name).is_some()
}

/// The name and the store folder of a registered project.
pub fn store(ctx: &Ctx, name: &str) -> Result<(String, String), Stop> {
    let table = project_table(&ctx.registry);
    find(&table, name).map(|project| (project.name.clone(), project.ai_dir.clone())).ok_or_else(|| unknown(name, &table))
}

/// The checkout of a registered project.
pub fn checkout(ctx: &Ctx, name: &str) -> Result<String, Stop> {
    let table = project_table(&ctx.registry);
    let project = find(&table, name).ok_or_else(|| unknown(name, &table))?;
    let repo = ctx.registry.project(&project.name).filter(|repo| exists(repo));
    repo.map(str::to_string).ok_or_else(|| Stop::message(format!("project '{}' has no checkout on this machine, so it has no code to search.", project.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_a_key_or_the_start_of_one_name_picks_a_project() {
        let project = |name: &str, key: &str| Project { name: name.into(), ai_dir: String::new(), key: key.into(), aliases: vec![name.to_lowercase(), key.to_lowercase()] };
        let table = [project("Stiletto-2349", "STI"), project("roads", "RDG"), project("roadmap", "MAP")];
        let name = |text: &str| find(&table, text).map(|project| project.name.as_str());
        assert_eq!((name("stil"), name(" rdg "), name("road"), name("st"), name("")), (Some("Stiletto-2349"), Some("roads"), None, None, None));
        assert_eq!(unknown("x", &[]), Stop::message("unknown project 'x' — registered: none registered."));
    }
}
