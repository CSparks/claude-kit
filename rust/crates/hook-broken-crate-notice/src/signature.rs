//! A writer that changes a shared function's signature while other files still call it is told which: until they
//! follow, the crate does not compile for anyone (KIT-T2535). Read from the edit's own old and new text.

use std::fs;
use std::path::Path;

use hook_core::Call;
use kit_base::paths;
use kit_store::exclusions::path_excluded;

use crate::CHECK_ID;

const FOLDERS: [&str; 4] = ["src", "tests", "examples", "benches"];
const SHOWN: usize = 6;
const READERS: usize = 8;

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `text` up to the body or the `;` that ends a signature; none when the text stops short of it.
fn head_of(text: &str) -> Option<&str> {
    let mut depth = 0i32;
    text.char_indices()
        .find(|(_, c)| {
            depth += i32::from(matches!(c, '(' | '[')) - i32::from(matches!(c, ')' | ']'));
            depth == 0 && matches!(c, '{' | ';')
        })
        .map(|(at, _)| &text[..at])
}

/// Each `pub` function of `text` whose signature it holds whole: its name, and the signature without its layout.
fn signatures(text: &str) -> Vec<(&str, String)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("fn ") {
        let line = text[..at].rsplit('\n').next().unwrap_or("").trim_start();
        if !line.starts_with("pub") {
            continue;
        }
        let rest = &text[at + 3..];
        let name = &rest[..rest.find(|c| !is_name(c)).unwrap_or(rest.len())];
        let Some(head) = head_of(rest).filter(|_| !name.is_empty()) else { continue };
        let plain: String = head.chars().filter(|c| !c.is_whitespace()).collect();
        found.push((name, plain.replace(",)", ")")));
    }
    found
}

fn calls(source: &str, name: &str) -> bool {
    source.match_indices(name).any(|(at, _)| {
        let (before, after) = (&source[..at], &source[at + name.len()..]);
        !before.ends_with(is_name) && !before.ends_with("fn ") && (after.starts_with('(') || after.starts_with("::<"))
    })
}

/// Every source file under `folder` but `edited`.
fn sources(folder: &Path, edited: &str, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let shown = entry.path().to_string_lossy().replace('\\', "/");
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            sources(&entry.path(), edited, found);
        } else if shown.ends_with(".rs") && !shown.eq_ignore_ascii_case(edited) {
            found.push(shown);
        }
    }
}

/// For each of `names`, the files that call it, read on several threads: a large crate read on one passes the hook's time.
fn callers(files: &[String], names: &[&str]) -> Vec<Vec<String>> {
    let share = files.len().div_ceil(READERS).max(1);
    let mut found: Vec<Vec<String>> = vec![Vec::new(); names.len()];
    std::thread::scope(|reading| {
        let read = |some: &[String]| {
            let mut hits = Vec::new();
            for file in some {
                let Ok(source) = fs::read_to_string(file) else { continue };
                hits.extend(names.iter().enumerate().filter(|(_, name)| calls(&source, name)).map(|(at, _)| (at, file.clone())));
            }
            hits
        };
        let readers: Vec<_> = files.chunks(share).map(|some| reading.spawn(move || read(some))).collect();
        for (at, file) in readers.into_iter().flat_map(|reader| reader.join().unwrap_or_default()) {
            found[at].push(file);
        }
    });
    found
}

/// The note for an edit that changed a signature other files of the crate still call.
pub(crate) fn note(call: &Call) -> Option<String> {
    let input = call.payload.tool_input();
    let text = |key: &str| input.get(key).and_then(|value| value.as_str());
    let (old, new) = (text("old_string")?, text("new_string")?);
    if call.payload.tool_name() != "Edit" {
        return None;
    }
    let file = text("file_path")?.replace('\\', "/");
    let (folder, _) = file.rsplit_once("/src/")?;
    let new = signatures(new);
    let changed: Vec<&str> = signatures(old)
        .iter()
        .filter(|(name, head)| new.iter().any(|(other, changed)| other == name && changed != head))
        .map(|(name, _)| *name)
        .collect();
    if changed.is_empty() {
        return None;
    }
    let root = paths::git_root(folder, &call.env);
    if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, &file) {
        return None;
    }
    let mut files = Vec::new();
    FOLDERS.iter().for_each(|one| sources(&Path::new(folder).join(one), &file, &mut files));
    let lines: Vec<String> = changed
        .iter()
        .zip(callers(&files, &changed))
        .filter_map(|(name, mut found)| {
            found.sort();
            let more = found.len().saturating_sub(SHOWN);
            let listed: Vec<&str> = found.iter().take(SHOWN).map(|path| path.strip_prefix(folder).unwrap_or(path).trim_start_matches('/')).collect();
            let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
            (!found.is_empty()).then(|| format!("`{name}` changed its signature and is still called in {}{rest}.", listed.join(", ")))
        })
        .collect();
    (!lines.is_empty()).then(|| {
        format!(
            "{}\nUntil they follow, no build of this crate passes, for any writer. Add the new form beside the old under \
             another name, or send every caller's edit now, in this batch.",
            lines.join("\n")
        )
    })
}
