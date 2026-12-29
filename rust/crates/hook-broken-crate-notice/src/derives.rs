//! A new file that derives an engine type in a crate built on rg-engine needs the import that gives the derive its
//! paths; without it the crate does not compile (KIT-T2536).

use std::fs;
use std::path::Path;

use hook_core::Call;
use kit_base::paths;
use kit_store::exclusions::path_excluded;

use crate::CHECK_ID;

const ENGINE_TYPES: [&str; 4] = ["Component", "Resource", "Event", "Message"];
const IMPORT: &str = "use rg_engine::derive_paths::*;";

fn derived(source: &str) -> Option<&str> {
    source
        .split("derive(")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .flat_map(|list| list.split(','))
        .map(str::trim)
        .find(|name| ENGINE_TYPES.contains(name))
}

/// Whether the package `file` belongs to names rg-engine among what it is built on.
fn on_the_engine(file: &str) -> bool {
    Path::new(file)
        .ancestors()
        .find_map(|folder| fs::read_to_string(folder.join("Cargo.toml")).ok())
        .is_some_and(|manifest| manifest.contains("rg-engine"))
}

/// The note for a call that created such a file without the import.
pub(crate) fn note(call: &Call) -> Option<String> {
    let response = call.payload.tool_response()?;
    if call.payload.tool_name() != "Write" || response["type"] != "create" {
        return None;
    }
    let file = response["filePath"].as_str()?.replace('\\', "/");
    let source = call.payload.tool_input().get("content")?.as_str()?;
    if !file.ends_with(".rs") || source.contains("derive_paths") || source.contains("bevy") {
        return None;
    }
    let name = derived(source)?;
    let root = paths::git_root(file.rsplit_once('/')?.0, &call.env);
    if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, &file) || !on_the_engine(&file) {
        return None;
    }
    Some(format!("{file} derives `{name}` and will not compile (E0433, `bevy_ecs` not found) without this line: {IMPORT}"))
}
