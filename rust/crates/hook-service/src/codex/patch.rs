//! Codex edits files with one tool, `apply_patch`, whose input is a patch over any number of files. The hooks judge one file a
//! call, so each file and each hunk of the patch becomes the input of the Write or Edit it amounts to.

use std::collections::HashSet;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::folder_moves::{enters_directory, folders_per_segment, Folder};
use kit_shell::shell_segments::segments;
use serde_json::{json, Value};

const PROGRAMS: [&str; 3] = ["apply_patch", "applypatch", "--codex-run-as-apply-patch"];
const PROGRAM_ENDINGS: [&str; 2] = [".exe", ".bat"];
/// What a shell may put something else for, or take out.
const SHELL_SIGNS: [char; 4] = ['$', '`', '"', '\''];
const BEGIN: &str = "*** Begin Patch";
const END: &str = "*** End Patch";
const ADD:&str = "*** Add File: ";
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

/// The changes of the first patch in `text`, and how much of the text it takes. Codex allows blanks before a header but not in
/// the hunks of a file, where such a line is one of the file's.
fn changes(text: &str) -> (Vec<Change<'_>>, usize) {
    let mut changes: Vec<Change> = Vec::new();
    let (mut begun, mut length) = (false, 0);
    for whole in text.split_inclusive('\n') {
        length += whole.len();
        let line = whole.trim_end_matches(['\r', '\n']);
        if !begun {
            begun = line.trim() == BEGIN;
            continue;
        }
        let in_hunks = changes.last().is_some_and(|change| change.mark == UPDATE);
        let header = if in_hunks { line.trim_end() } else { line.trim() };
        // In a shell's text a quote may follow, and more commands.
        if header.starts_with(END) {
            length -= whole.trim_start().len() - END.len();
            break;
        }
        if let Some((mark, path)) = [ADD, DELETE, UPDATE].iter().find_map(|mark| Some((*mark, header.strip_prefix(mark)?))) {
            changes.push(Change { mark, path, moved_to: None, hunks: Vec::new() });
            continue;
        }
        let Some(change) = changes.last_mut() else { continue };
        if let Some(path) = header.strip_prefix(MOVE).filter(|_| change.hunks.is_empty() && change.moved_to.is_none()) {
            change.moved_to = Some(path);
        } else if header.starts_with(HUNK) {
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
    (changes, length)
}

/// The edits of `patch`, their paths absolute. A file it deletes or moves away is one that is left empty.
pub fn edits(patch: &str, cwd: &str) -> Result<Vec<Edit>, String> {
    edits_of(&changes(patch).0, cwd)
}

fn edits_of(changes: &[Change], cwd: &str) -> Result<Vec<Edit>, String> {
    // Codex leaves a tab or a line break out of a path, and so writes to another one.
    if let Some(path) = changes.iter().flat_map(|change| [Some(change.path), change.moved_to]).flatten().find(|path| path.contains(char::is_control)) {
        return Err(format!("the patch names a file by a path with a control character: {path:?}"));
    }
    let absolute = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    let write = |path: &str, text: String| {
        let path = absolute(path);
        Edit { tool: "Write", input: json!({ "file_path": path, "content": text }), path }
    };
    let mut edits = Vec::new();
    for change in changes {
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
    if edits.is_empty() { Err("the patch names no file".to_string()) } else { Ok(edits) }
}

/// Whether `command` names Codex's patch program as a word, not as a part of a file's name.
fn names_program(command: &str) -> bool {
    let is_edge = |at: Option<char>| at.is_none_or(|at| !at.is_alphanumeric() && !"_-.".contains(at));
    PROGRAMS.iter().any(|program| {
        command.match_indices(program).any(|(at, _)| {
            let after = &command[at + program.len()..];
            let after = PROGRAM_ENDINGS.iter().find_map(|ending| after.strip_prefix(ending)).unwrap_or(after);
            is_edge(command[..at].chars().next_back()) && is_edge(after.chars().next())
        })
    })
}

/// The folders the shell may be in where `command` has the patch that begins `at`.
fn folders_at(command: &str, at: usize, start: &str, shell: &str, env: &Env) -> Vec<Folder> {
    let before = &command[..at];
    // The quote that opens the patch; the one that closes a heredoc's word stays.
    let opened = before.trim_end().strip_suffix(['"', '\'']).map(|text| text.strip_suffix('@').unwrap_or(text));
    let before = opened.filter(|text| text.is_empty() || text.ends_with(char::is_whitespace)).unwrap_or(before);
    // A word in the patch's place, so that it has a segment.
    let line = format!("{before} x");
    let parts = segments(&line, shell).parts;
    folders_per_segment(&line, &parts, start, shell, env, &enters_directory).pop().unwrap_or_else(|| vec![Some(start.to_string())])
}

/// The edits of every patch written out in a `command` for Codex's patch program; none when it names no such program. An error
/// is a patch whose files cannot be told from the text.
pub fn in_shell(command: &str, start: &str, shell: &str, env: &Env) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::new();
    let mut from = 0;
    if !names_program(command) {
        return Ok(edits);
    }
    while let Some(at) = command[from..].find(BEGIN).map(|at| from + at) {
        let (changes, length) = changes(&command[at..]);
        let is_open = |change: &Change| [Some(change.path), change.moved_to].into_iter().flatten().any(|path| path.contains(SHELL_SIGNS));
        if changes.iter().any(is_open) {
            return Err("the shell makes a path of the patch".to_string());
        }
        for folder in folders_at(command, at, start, shell, env) {
            edits.extend(edits_of(&changes, &folder.ok_or("the folder of the patch cannot be told")?)?);
        }
        from = at + length;
    }
    Ok(edits)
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
        let found: Vec<(&str, Value)> = edits(PATCH, cwd).unwrap().into_iter().map(|edit| (edit.tool, edit.input)).collect();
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
        assert_eq!(files(edits(PATCH, cwd).unwrap()).len(), 5);
        assert!(edits("no patch at all", cwd).is_err());
    }

    fn at(path: &str) -> String {
        jspath::resolve(Style::native(), if cfg!(windows) { "C:\\repo" } else { "/repo" }, &[path])
    }

    fn paths(found: Result<Vec<Edit>, String>) -> Vec<String> {
        found.unwrap().into_iter().map(|edit| edit.path).collect()
    }

    /// As codex-rs/apply-patch/src/streaming_parser.rs reads them, at rust-v0.179.0.
    #[test]
    fn a_header_counts_with_the_blanks_codex_allows_and_only_where_it_does() {
        let patch = " *** Begin Patch\r\n\t*** Add File: a\n+1\n  *** Delete File: b \n *** Update File: c\n@@\n *** Delete File: text\n-x\n+y\n*** Move to: text\n*** Add File: d\n+*** Add File: text\n *** End Patch\n*** Add File: after";
        assert_eq!(paths(edits(patch, &at(""))), ["a", "b", "c", "d"].map(at));
        for path in ["src\t/a", "a\u{7}"] {
            assert!(edits(&format!("*** Begin Patch\n*** Add File: {path}\n+1\n*** End Patch"), &at("")).is_err(), "{path:?}: Codex writes to another path");
        }
    }

    #[test]
    fn a_patch_sent_through_a_shell_is_judged_in_the_folder_the_shell_is_in() {
        let temp = hook_core::testing::TempDir::new("codex-shell-patch");
        std::fs::create_dir_all(temp.path("sub")).unwrap();
        let (cwd, env) = (temp.path(""), Env::from_process());
        let body = "*** Begin Patch\n*** Add File: a\n+1\n*** End Patch";
        let found = |command: &str, shell: &str| in_shell(command, &cwd, shell, &env);
        let seen = |command: &str, shell: &str| paths(found(command, shell)).iter().map(|path| path.replace('\\', "/")).collect::<Vec<_>>();
        let named = |path: &str| temp.path(path).replace('\\', "/");
        for (command, shell) in [
            (format!("echo hi; apply_patch <<'EOF'\n{body}\nEOF"), "bash"),
            (format!("apply_patch \"{body}\""), "bash"),
            (format!("cat <<'EOF' | applypatch\n{body}\nEOF"), "bash"),
            (format!("@'\n{body}\n'@ | apply_patch"), "powershell"),
            (format!("& 'C:\\x\\apply_patch.bat' @'\n{body}\n'@"), "powershell"),
        ] {
            assert_eq!(seen(&command, shell), [named("a")], "{command}");
        }
        assert_eq!(seen(&format!("cd sub && apply_patch <<'EOF' && echo done\n{body}\nEOF"), "bash"), [named("sub/a")]);
        for (command, shell) in [
            (format!("cd sub && apply_patch <<'EOF'\n{body}\nEOF"), "bash"),
            (format!("cd sub && apply_patch <<\"EOF\"\n{body}\nEOF\n"), "bash"),
            (format!("cd sub && apply_patch \"{body}\""), "bash"),
            (format!("cd sub; @'\n{body}\n'@ | apply_patch"), "powershell"),
            (format!("Set-Location sub; apply_patch @\"\n{body}\n\"@"), "powershell"),
        ] {
            assert_eq!(seen(&command, shell), [named("sub/a")], "{command}");
        }
        assert_eq!(seen(&format!("apply_patch '{body}'; cd sub; apply_patch '{body}'"), "bash"), [named("a"), named("sub/a")]);
        assert_eq!(seen(&format!("cd sub || apply_patch '{body}'"), "bash"), [named("sub/a"), named("a")], "either");
        assert!(found(&format!("cd $there && apply_patch '{body}'"), "bash").is_err());
        for unread in ["apply_patch $'*** Begin Patch\\n*** Add File: a\\n+1\\n*** End Patch'", "apply_patch \"*** Begin Patch\n*** Add File: $name\n+1\n*** End Patch\""] {
            assert!(found(unread, "bash").is_err(), "{unread}");
        }
        for other in ["grep -n '*** Begin Patch' src/apply_patch.rs", "echo '*** Begin Patch'", "apply_patch < fix.patch", "ls"] {
            assert!(seen(other, "bash").is_empty(), "{other}");
        }
    }
}
