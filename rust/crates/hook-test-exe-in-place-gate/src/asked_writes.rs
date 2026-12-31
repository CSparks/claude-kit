//! Under auto mode Claude Code puts a question on screen before some shell calls that write or delete a program in
//! `target/debug`, and the agent's call waits for the click, for hours when nobody sees it (KIT-T2646). Such a call is
//! refused with a folder that raises no question.

use std::sync::LazyLock;

use kit_shell::command_leads::{command_leads, without_data_segment_arguments};
use regex::Regex;

pub const ID: &str = "build-folder-program";
/// Where a copy goes instead, below the root of the repo.
const COPIES: &str = "target/run";

static BUILD_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[/\\])target[/\\]debug(?:[/\\]|$)").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

fn is_program(word: &str) -> bool {
    word.to_ascii_lowercase().ends_with(".exe")
}

/// `path` as named from `folder`, a folder the line went into; a full path stands alone.
fn below(folder: &str, path: &str) -> String {
    let is_full = path.starts_with(['/', '\\', '~', '$']) || path.as_bytes().get(1) == Some(&b':');
    if folder.is_empty() || is_full {
        return path.to_string();
    }
    let mut parts: Vec<&str> = folder.split(['/', '\\']).collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| !last.is_empty() && *last != "..") => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// The program in a `target/debug` folder that a command line copies there, moves or deletes.
pub fn written_program(command: &str) -> Option<String> {
    if !command.to_ascii_lowercase().contains(".exe") {
        return None;
    }
    let mut folder = String::new();
    command_leads(&without_data_segment_arguments(command)).into_iter().find_map(|lead| {
        let names = lead.args.iter().take_while(|word| !word.contains(['<', '>'])).filter(|word| !word.starts_with('-'));
        let names = names.map(|word| word.trim_matches(['"', '\'', ')']));
        if lead.tool == "cd" {
            folder = names.last().map_or_else(String::new, |to| below(&folder, to));
            return None;
        }
        let paths: Vec<String> = names.map(|name| if BUILD_FOLDER.is_match(name) { name.to_string() } else { below(&folder, name) }).collect();
        let written = match lead.tool.as_str() {
            "rm" | "mv" => &paths[..],
            "cp" => paths.last().map_or(&[][..], std::slice::from_ref),
            _ => return None,
        };
        let holds_a_program = |path: &str| is_program(path) || (lead.tool != "rm" && paths.iter().any(|path| is_program(path)));
        written.iter().find(|path| BUILD_FOLDER.is_match(path) && holds_a_program(path)).map(|path| path.to_string())
    })
}

pub fn message(path: &str, footer: &str) -> String {
    format!(
        "\nBLOCKED: this writes or deletes a program in a target/debug folder: {path} ({ID}).\n  Claude Code may put a question on screen before such a call, and the call waits until somebody clicks: agents hung for 11 minutes to an hour on it.\nA copy to run goes to {COPIES}, which raises no question; delete it there when done:\n  mkdir -p {COPIES} && cp target/debug/<name>.exe {COPIES}/<name>-<tag>.exe\nA program that reads files beside its exe is told the folder (BEVY_ASSET_ROOT for a Bevy game) or gets them copied too.\nA copy or an old test program that already lies in target/debug stays there.\n{footer}"
    )
}

#[cfg(test)]
mod tests {
    use super::written_program;

    #[test]
    fn a_program_copied_into_moved_in_or_deleted_from_the_build_folder_is_found() {
        for (command, path) in [
            ("cp target/debug/examples/a.exe target/debug/examples/a-r2.exe && ls", "target/debug/examples/a-r2.exe"),
            ("export A=1; cd /d/dev/x; cp -f \"target/debug/a.exe\" \"D:/dev/x/target/debug/b.exe\" 2>/dev/null", "D:/dev/x/target/debug/b.exe"),
            ("cp target/release/a.exe target/debug/", "target/debug/"),
            ("cp ../../target/debug/deps/a-1.exe ../../target/debug/deps/a-first.exe", "../../target/debug/deps/a-first.exe"),
            ("git status; rm -f target/debug/deps/a.exe target/debug/deps/b.exe", "target/debug/deps/a.exe"),
            ("rm tests/tmp.rs && rm target/run/a.exe target/debug/deps/b.exe", "target/debug/deps/b.exe"),
            ("mv target/debug/a.exe target/run/a.exe", "target/debug/a.exe"),
            ("cd /d/dev/x/target/debug/deps; rm a.exe b.exe", "/d/dev/x/target/debug/deps/a.exe"),
            ("cd D:/dev/x && cd target && cp run/a.exe debug/a.exe", "D:/dev/x/target/debug/a.exe"),
            ("cd /d/x/target/run && cp ../debug/a.exe ../debug/deps/b.exe", "/d/x/target/debug/deps/b.exe"),
        ] {
            assert_eq!(written_program(command).as_deref(), Some(path), "{command}");
        }
    }

    #[test]
    fn a_program_that_is_only_read_or_lies_elsewhere_is_let_through() {
        for command in [
            "cp target/debug/a.exe target/run/a-r2.exe",
            "mkdir -p target/run && cp target/debug/examples/a.exe target/run/",
            "rm target/run/a-r2.exe target/debug/notes.txt",
            "target/debug/a.exe --help",
            "ls target/debug/deps/a.exe",
            "cd target/debug; cp a.exe ../run/a.exe",
            "cd target/debug; cp a.exe /d/x/target/run/a.exe; cd ../..; rm target/run/a.exe",
            "cp target/debug/a.d target/debug/b.d; echo a.exe",
            "git commit -m \"rm target/debug/a.exe; cp a.exe target/debug/b.exe\"",
        ] {
            assert_eq!(written_program(command), None, "{command}");
        }
    }
}
