//! The registered project a name of the command line stands for (scripts/q-project.mjs).

use kit_base::jstext;
use kit_store::frameworks::cap_routing::{match_project as find, project_table, Project};

use crate::ctx::{exists, Ctx};
use crate::Stop;

const NAMES_SHOWN: usize = 12;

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

/// The id key of a registered project, in capitals.
pub fn scope(ctx: &Ctx, name: &str) -> Result<String, Stop> {
    let table = project_table(&ctx.registry);
    let project = find(&table, name).ok_or_else(|| unknown(name, &table))?;
    if project.key.is_empty() {
        return Err(Stop::message(format!("project '{}' has no ids.key in its config.yml, so it has no scope to search.", project.name)));
    }
    Ok(project.key.to_uppercase())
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
    fn an_empty_registry_is_said() {
        assert_eq!(unknown("x", &[]), Stop::message("unknown project 'x' — registered: none registered."));
    }
}
