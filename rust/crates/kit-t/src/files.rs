//! The source files a ticket names, in its `files:` list (scripts/t/files.mjs). The History line counts the paths and names
//! none: a named one would keep matching the open-bug check after it left the list.

use kit_base::jstext::trim;
use kit_store::command::Call;
use kit_store::tickets::frontmatter::{list_field, set_field};
use kit_store::tickets::md_body::{append_under_section, stamp};

use crate::item_file::find_with_front;
use crate::{thrown, usage, Done, Stop, Task};

fn unique(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in paths {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

fn named(paths: &[String]) -> Result<Vec<String>, String> {
    let paths = unique(paths.iter().map(|path| trim(path).replace('\\', "/")).filter(|path| !path.is_empty()));
    if paths.is_empty() {
        return Err("t files: name at least one path".to_string());
    }
    match paths.iter().find(|path| path.contains([',', '[', ']'])) {
        Some(bad) => Err(format!("t files: '{bad}' holds a comma or bracket, which the list cannot carry")),
        None => Ok(paths),
    }
}

fn change(call: &Call, root: &str, id: &str, paths: &[String], mode: &str) -> Result<Vec<String>, String> {
    let mut item = find_with_front(root, id)?;
    let (named, held) = (named(paths)?, list_field(&item.fm, "files"));
    let count = named.len();
    let files = match mode {
        "add" => unique(held.into_iter().chain(named)),
        "remove" => {
            if let Some(missing) = named.iter().find(|path| !held.contains(path)) {
                return Err(format!("t files: {id} does not list {missing}"));
            }
            held.into_iter().filter(|path| !named.contains(path)).collect()
        }
        _ => named,
    };
    item.fm = set_field(&item.fm, "files", &format!("[{}]", files.join(", ")));
    let line = format!("- [{}] (files) {mode} {count} path{}, list now {}", stamp(call.now_ms), if count == 1 { "" } else { "s" }, files.len());
    item.rest = append_under_section(&item.rest, "History", &line);
    item.save(call).map(|()| files)
}

pub fn files(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    if id.is_empty() || task.rest.len() < 2 {
        return Err(Stop::misused(usage::FILES));
    }
    let mode = match (task.flags.is_given("add"), task.flags.is_given("remove")) {
        (true, true) => return Err(Stop::misused("t files: --add and --remove are exclusive")),
        (true, false) => "add",
        (false, true) => "remove",
        (false, false) => "set",
    };
    let files = change(task.call, &task.root, &id, &task.rest[1..], mode).map_err(thrown)?;
    task.refresh();
    task.say(format!("files: {id} {mode} -> {}", files.join(", ")));
    Ok(())
}
