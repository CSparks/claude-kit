//! Codex edits files with one tool, `apply_patch`, whose input is a patch over any number of files. The hooks judge one file a
//! call, so each file and each hunk of the patch becomes the input of the Write or Edit it amounts to.

use std::collections::HashSet;

use kit_base::jspath::{self, Style};
use serde_json::{json, Value};

const ADD: &str = "*** Add File: ";
const DELETE: &str = "*** Delete File: ";
const UPDATE: &str = "*** Update File: ";
const MOVE: &str = "*** Move to: ";
const HUNK: &str = "@@";
const MARK: &str = "*** ";

#[derive(Default)]
struct Hunk<'a> {
    old: Vec<&'a str>,
    new: Vec<&'a str>,
    added: Vec<&'a str>,
}

struct Change<'a> {
    mark: &'a str,
    path: &'a str,
    moved_to: Option<&'a str>,
    hunks: Vec<Hunk<'a>>,
}

/// One Write or Edit.
pub struct Edit {
    pub tool: &'static str,
    pub path: String,
    pub input: Value,
}

fn changes(patch: &str) -> Vec<Change<'_>> {
    let mut changes: Vec<Change> = Vec::new();
    for line in patch.lines() {
        if let Some((mark, path)) = [ADD, DELETE, UPDATE].iter().find_map(|mark| Some((*mark, line.strip_prefix(mark)?))) {
            changes.push(Change { mark, path: path.trim(), moved_to: None, hunks: Vec::new() });
            continue;
        }
        let Some(change) = changes.last_mut() else { continue };
        if let Some(path) = line.strip_prefix(MOVE) {
            change.moved_to = Some(path.trim());
        } else if line.starts_with(HUNK) {
            change.hunks.push(Hunk::default());
        } else if !line.starts_with(MARK) {
            if change.hunks.is_empty() {
                change.hunks.push(Hunk::default());
            }
            let hunk = change.hunks.last_mut().expect("one was pushed");
            match line.split_at_checked(1) {
                Some(("+", text)) => {
                    hunk.new.push(text);
                    hunk.added.push(text);
                }
                Some(("-", text)) => hunk.old.push(text),
                Some((" ", text)) => {
                    hunk.old.push(text);
                    hunk.new.push(text);
                }
                _ => {
                    hunk.old.push(line);
                    hunk.new.push(line);
                }
            }
        }
    }
    changes
}

/// The edits of `patch`, their paths absolute. A file it deletes or moves away is one that is left empty.
pub fn edits(patch: &str, cwd: &str) -> Vec<Edit> {
    let absolute = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    let write = |path: &str, text: String| {
        let path = absolute(path);
        Edit { tool: "Write", input: json!({ "file_path": path, "content": text }), path }
    };
    let mut edits = Vec::new();
    for change in changes(patch) {
        let added = || change.hunks.iter().flat_map(|hunk| &hunk.added).map(|line| format!("{line}\n")).collect::<String>();
        match (change.mark, change.moved_to) {
            (UPDATE, None) => edits.extend(change.hunks.iter().map(|hunk| {
                let path = absolute(change.path);
                Edit { tool: "Edit", input: json!({ "file_path": path, "old_string": hunk.old.join("\n"), "new_string": hunk.new.join("\n") }), path }
            })),
            (UPDATE, Some(to)) => edits.extend([write(change.path, String::new()), write(to, added())]),
            _ => edits.push(write(change.path, added())),
        }
    }
    edits
}

/// One edit of each file: after the patch the hooks read the file itself.
pub fn files(edits: Vec<Edit>) -> Vec<Edit> {
    let mut seen = HashSet::new();
    edits.into_iter().filter(|edit| seen.insert(edit.path.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "*** Begin Patch\n*** Add File: new.rs\n+one\n+two\n*** Update File: src/a.rs\n@@ fn main\n keep\n-old\n+new\n\n@@\n-x\n+y\n*** End of File\n*** Update File: b.rs\n*** Move to: c.rs\n@@\n z\n+moved\n*** Delete File: gone.rs\n*** End Patch";

    #[test]
    fn each_file_and_hunk_of_a_patch_is_the_write_or_edit_it_amounts_to() {
        let cwd = if cfg!(windows) { "C:\\repo" } else { "/repo" };
        let at = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
        let found: Vec<(&str, Value)> = edits(PATCH, cwd).into_iter().map(|edit| (edit.tool, edit.input)).collect();
        assert_eq!(
            found,
            [
                ("Write", json!({ "file_path": at("new.rs"), "content": "one\ntwo\n" })),
                ("Edit", json!({ "file_path": at("src/a.rs"), "old_string": "keep\nold\n", "new_string": "keep\nnew\n" })),
                ("Edit", json!({ "file_path": at("src/a.rs"), "old_string": "x", "new_string": "y" })),
                ("Write", json!({ "file_path": at("b.rs"), "content": "" })),
                ("Write", json!({ "file_path": at("c.rs"), "content": "moved\n" })),
                ("Write", json!({ "file_path": at("gone.rs"), "content": "" })),
            ]
        );
        assert_eq!(files(edits(PATCH, cwd)).len(), 5);
        assert!(edits("no patch at all", cwd).is_empty());
    }
}
