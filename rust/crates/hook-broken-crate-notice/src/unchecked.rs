//! The crate check's record, asked at the edit: a source edit is in every writer's build as it lands, so a writer
//! hears at its first edit of a crate since its last passing check, and at each edit that links a module nothing shows
//! compiled (KIT-T2557, KIT-T2558). The hand-back hold asks the same record at the end.

use std::fs;
use std::time::UNIX_EPOCH;

use hook_core::Call;
use hook_file_rules::crate_checks::{last_green, private_passed_at, read_checks};
use kit_base::paths;
use kit_store::exclusions::path_excluded;
use kit_store::tool_writes::writer_id;
use serde_json::{Map, Value};

use crate::unlinked::Shared;
use crate::CHECK_ID;

/// The text the edit replaced and the text it put there.
fn texts(call: &Call) -> Option<(&str, &str)> {
    let input = call.payload.tool_input();
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    match call.payload.tool_name() {
        "Edit" => Some((text("old_string")?, text("new_string")?)),
        "Write" => Some((call.payload.tool_response()?["originalFile"].as_str().unwrap_or(""), text("content")?)),
        _ => None,
    }
}

/// Each `mod name;` line of `text`, and whether a `cfg` stands in front of it.
fn mod_lines(text: &str) -> Vec<(&str, bool)> {
    let mut found = Vec::new();
    let mut guarded = false;
    for line in text.lines() {
        let mut rest = line.trim();
        while rest.starts_with("#[") {
            guarded |= rest.starts_with("#[cfg(");
            rest = rest.split_once(']').map_or("", |(_, after)| after.trim_start());
        }
        if rest.is_empty() || rest.starts_with("//") {
            continue;
        }
        if rest.starts_with("pub") {
            rest = rest.split_once(' ').map_or("", |(_, after)| after);
        }
        if let Some(name) = rest.strip_prefix("mod ").and_then(|named| named.split_once(';')).map(|(name, _)| name.trim()) {
            found.push((name, guarded));
        }
        guarded = false;
    }
    found
}

/// When the file `mod name;` in `parent` names last changed; `i64::MAX` with no such file yet.
fn changed_at(parent: &str, name: &str) -> i64 {
    let Some((folder, file)) = parent.rsplit_once('/') else { return i64::MAX };
    let stem = file.trim_end_matches(".rs");
    let base = if matches!(stem, "lib" | "main" | "mod") { folder.to_string() } else { format!("{folder}/{stem}") };
    [format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")]
        .iter()
        .find_map(|path| fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .and_then(|at| i64::try_from(at.as_millis()).ok())
        .unwrap_or(i64::MAX)
}

/// The modules the edit linked for every build with nothing to show them compiled: one is shown compiled when the
/// line stood behind a `cfg` before and the writer's private check passed since the module's file last changed.
fn linked_unchecked(file: &str, old: &str, new: &str, passed: impl Fn() -> i64) -> Vec<String> {
    let new: Vec<&str> = mod_lines(new).into_iter().map(|(name, _)| name).collect();
    if new.is_empty() {
        return Vec::new();
    }
    let old = mod_lines(old);
    let now = fs::read_to_string(file).unwrap_or_default();
    mod_lines(&now)
        .into_iter()
        .filter(|&(name, guarded)| !guarded && new.contains(&name) && !old.contains(&(name, false)))
        .map(|(name, _)| name)
        .filter(|name| !old.contains(&(name, true)) || changed_at(file, name) > passed())
        .map(str::to_string)
        .collect()
}

/// The note for an edit of a shared crate's source.
pub(crate) fn note(call: &Call) -> Option<String> {
    let (old, new) = texts(call)?;
    let file = call.payload.tool_input().get("file_path")?.as_str()?.replace('\\', "/");
    let (folder, _) = file.rsplit_once("/src/").filter(|_| file.ends_with(".rs"))?;
    let shared = Shared::of(folder)?;
    let root = paths::git_root(folder, &call.env);
    if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, &file) {
        return None;
    }
    let turns = tree_changes::turns_of(call);
    let writer = writer_id(call.payload.session_id(), &call.agent());
    let green = last_green(&read_checks(&turns, &root, &call.env), &writer, folder);

    // What each crate's newest passing check was when the writer was last told of it.
    let slot = format!("edit-unchecked-{}", writer.replace('|', "-"));
    let mut told = turns.read(&root, &slot).and_then(|held| held.as_object().cloned()).unwrap_or_else(Map::new);
    // A file just created is in no build until a `mod` line links it.
    let created = call.payload.tool_response().is_some_and(|response| response["type"] == "create");
    let due = !created && told.get(folder).and_then(Value::as_i64) != Some(green);
    if due {
        told.insert(folder.to_string(), Value::from(green));
        turns.write(&root, &Value::Object(told), &slot);
    }

    let linked = linked_unchecked(&file, old, new, || private_passed_at(&turns, &root, &writer, &shared.package, &call.env));
    if !linked.is_empty() {
        let named: Vec<String> = linked.iter().map(|name| format!("`mod {name};`")).collect();
        return Some(format!(
            "{} now links a file no check of yours shows compiled: every writer's build reads it. Put \
             `#[cfg(wip_<your name>)]` on the line above now, run `{}`, and drop the cfg line when it passes. A file that \
             cannot compile behind the line (code moved out of another) takes `{}` at once instead.",
            named.join(", "),
            shared.private_check(),
            shared.check()
        ));
    }
    due.then(|| {
        format!(
            "This edit is in every writer's build of {} as it lands, and no check of yours has passed since. As soon as \
             the edits that belong together are in, before anything else, run `{}`: a private type, a missed caller or a \
             missing import shows there, and otherwise first in another writer's build.",
            shared.package,
            shared.check()
        )
    })
}
