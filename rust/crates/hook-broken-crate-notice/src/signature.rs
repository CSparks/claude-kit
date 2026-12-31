//! A writer that changes a shared function's signature while other files still call it is told which: until they
//! follow, the crate does not compile for anyone (KIT-T2535). Read from the edit's own old and new text; a caller is a
//! call with the old number of arguments that no edit of the same message moves (KIT-T2658).

use std::fs;
use std::path::Path;

use hook_core::Call;
use kit_base::paths;
use kit_store::exclusions::path_excluded;
use serde_json::{json, Value};

use crate::arguments::{calls, signatures};
use crate::claims::Batch;
use crate::CHECK_ID;

const FOLDERS: [&str; 4] = ["src", "tests", "examples", "benches"];
const SHOWN: usize = 6;
const READERS: usize = 8;
/// The claim's key: the functions whose signature the edit changed.
const CHANGED: &str = "signatures";

struct Changed<'a> {
    name: &'a str,
    method: bool,
    /// The arguments a call passed before the edit.
    arguments: usize,
    /// Whether a call passes as many now, so only an edit of the call shows that it follows.
    as_many: bool,
}

impl<'a> Changed<'a> {
    fn of(claim: &'a Value) -> Option<Self> {
        Some(Self {
            name: claim["name"].as_str()?,
            method: claim["method"].as_bool()?,
            arguments: usize::try_from(claim["arguments"].as_u64()?).ok()?,
            as_many: claim["as_many"].as_bool()?,
        })
    }

    /// Whether `file`, which holds `source`, still calls the old form once the edits of `batch` are in.
    fn is_called_in(&self, file: &str, source: &str, batch: &Batch) -> bool {
        source.contains(self.name)
            && calls(&batch.left(file, source.to_string()), self.name, self.method, Some(self.arguments))
            && !(self.as_many && batch.puts(file).any(|put| calls(put, self.name, self.method, None)))
    }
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

/// For each of `changed`, the files that call it, read on several threads: a large crate read on one passes the hook's time.
fn callers(files: &[String], changed: &[Changed], batch: &Batch) -> Vec<Vec<String>> {
    let share = files.len().div_ceil(READERS).max(1);
    let mut found: Vec<Vec<String>> = vec![Vec::new(); changed.len()];
    std::thread::scope(|reading| {
        let read = |some: &[String]| {
            let mut hits = Vec::new();
            for file in some {
                let Ok(source) = fs::read_to_string(file) else { continue };
                hits.extend(changed.iter().enumerate().filter(|(_, one)| one.is_called_in(file, &source, batch)).map(|(at, _)| (at, file.clone())));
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

/// The functions an edit of a crate's source gave another signature.
pub(crate) fn claim(call: &Call) -> Option<(String, Value)> {
    let input = call.payload.tool_input();
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let (old, new) = (text("old_string")?, text("new_string")?);
    if call.payload.tool_name() != "Edit" {
        return None;
    }
    let file = text("file_path")?.replace('\\', "/");
    let (folder, _) = file.rsplit_once("/src/")?;
    let new = signatures(new);
    let changed: Vec<Value> = signatures(old)
        .iter()
        .filter(|was| !new.contains(was))
        .filter_map(|was| {
            let now = new.iter().find(|now| now.name == was.name)?;
            Some(json!({ "name": was.name, "method": was.method, "arguments": was.arguments,
                "as_many": now.arguments == was.arguments && now.method == was.method }))
        })
        .collect();
    if changed.is_empty() {
        return None;
    }
    let root = paths::git_root(folder, &call.env);
    (paths::adopted(&root) && !path_excluded(&root, CHECK_ID, &file)).then(|| (CHANGED.to_string(), Value::Array(changed)))
}

/// The note for the changed signatures of `claim` other files of the crate still call.
pub(crate) fn told(claim: &Value, batch: &Batch) -> Option<String> {
    let changed: Vec<Changed> = claim[CHANGED].as_array()?.iter().filter_map(Changed::of).collect();
    let file = claim["file"].as_str()?.replace('\\', "/");
    let (folder, _) = file.rsplit_once("/src/")?;
    let mut files = Vec::new();
    FOLDERS.iter().for_each(|one| sources(&Path::new(folder).join(one), &file, &mut files));
    let lines: Vec<String> = changed
        .iter()
        .zip(callers(&files, &changed, batch))
        .filter_map(|(one, mut found)| {
            found.sort();
            let more = found.len().saturating_sub(SHOWN);
            let listed: Vec<&str> = found.iter().take(SHOWN).map(|path| path.strip_prefix(folder).unwrap_or(path).trim_start_matches('/')).collect();
            let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
            (!found.is_empty()).then(|| format!("`{}` changed its signature and is still called in {}{rest}.", one.name, listed.join(", ")))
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
