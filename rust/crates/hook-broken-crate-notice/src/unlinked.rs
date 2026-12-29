//! A writer that creates a source file is told how to compile it before a `mod` line links it into the shared crate:
//! no build reads an unlinked file, so its first compile would otherwise break the crate for every writer.

use std::fs;
use std::path::Path;

use hook_core::Call;
use kit_base::paths;
use kit_store::exclusions::path_excluded;

use crate::unlanded::tail;
use crate::CHECK_ID;

/// Opens the note; a transcript that holds it has been told.
const OPENING: &str = "No build compiles a new source file until a `mod` line names it";

/// The note for a call that created a module file of an existing crate, once per writer.
pub(crate) fn note(call: &Call) -> Option<String> {
    let response = call.payload.tool_response()?;
    if call.payload.tool_name() != "Write" || response["type"] != "create" {
        return None;
    }
    let file = response["filePath"].as_str()?.replace('\\', "/");
    let module = module_of(&file)?;
    let (folder, _) = file.rsplit_once("/src/")?;
    let target = if Path::new(folder).join("src/lib.rs").is_file() {
        "--lib".to_string()
    } else if Path::new(folder).join("src/main.rs").is_file() {
        "--bin <binary>".to_string()
    } else {
        return None;
    };
    let package = package_of(&fs::read_to_string(Path::new(folder).join("Cargo.toml")).ok()?)?;
    let root = paths::git_root(folder, &call.env);
    if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, &file) || tail(&call.transcript()).contains(OPENING) {
        return None;
    }
    Some(format!(
        "{OPENING}, so a fault in it first shows as a broken crate for every writer. Compile it before linking it for \
         them: add `#[cfg(wip_<your name>)] mod {module};`, run `cargo rustc -p {package} {target} --profile check -- \
         --cfg wip_<your name>`, and drop the cfg line when it passes. Other builds skip it (they warn of an unknown cfg); \
         the check queues like any build."
    ))
}

/// The name a `mod` line gives the file; none for a crate root or a file outside `src/`.
fn module_of(file: &str) -> Option<String> {
    let (_, inside) = file.rsplit_once("/src/")?;
    let stem = inside.strip_suffix(".rs")?;
    if inside == "lib.rs" || inside == "main.rs" || inside.starts_with("bin/") {
        return None;
    }
    let mut parts = stem.rsplit('/');
    match parts.next()? {
        "mod" => parts.next(),
        name => Some(name),
    }
    .map(str::to_string)
}

fn package_of(manifest: &str) -> Option<String> {
    let after = manifest.split("[package]").nth(1)?;
    let line = after.lines().take_while(|line| !line.starts_with('[')).find_map(|line| line.trim().strip_prefix("name"))?;
    Some(line.trim_start().strip_prefix('=')?.trim().trim_matches('"').to_string())
}
