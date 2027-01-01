//! Under auto mode Claude Code puts a question on screen before some shell calls that write or delete a program in
//! `target/debug`, and the agent's call waits for the click, for hours when nobody sees it (KIT-T2646). Such a call is
//! refused with a folder that raises no question.

use std::sync::LazyLock;

use kit_shell::command_leads::{command_leads, without_data_segment_arguments};
use kit_shell::lead_command_walk::MAX_NESTING;
use regex::Regex;

pub const ID: &str = "build-folder-program";
/// Where a copy goes instead, below the root of the repo.
const COPIES: &str = "target/run";
/// What stands for the path where the commands nest deeper than [`MAX_NESTING`].
const NOT_READ: &str = "(commands nested too deep to read; write them one after the other)";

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

/// `command` with each `$( … )` as one word, the program it names or else a variable, and the commands inside them.
fn as_words(command: &str) -> (String, Vec<&str>) {
    let (mut text, mut inner, mut from) = (String::new(), Vec::new(), 0);
    while let Some(open) = command[from..].find("$(").map(|at| from + at) {
        let body = open + "$(".len();
        let mut depth = 1usize;
        let end = command[body..].char_indices().find_map(|(at, letter)| {
            match letter {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(body + at)
        });
        let Some(end) = end else { break };
        let held = &command[body..end];
        // Inside the string of a runner the sign is escaped.
        text.push_str(command[from..open].trim_end_matches('\\'));
        text.push_str(held.split([' ', '\t', '\n', '"', '\'', ')']).find(|word| is_program(word)).unwrap_or("$_"));
        inner.push(held);
        from = end + 1;
    }
    text.push_str(&command[from..]);
    (text, inner)
}

/// Adds `command` and those nested in it that name a program, each with its words. False when they nest deeper than
/// [`MAX_NESTING`].
fn collect<'a>(command: &'a str, depth: usize, found: &mut Vec<(&'a str, String)>) -> bool {
    if !command.to_ascii_lowercase().contains(".exe") {
        return true;
    }
    if depth > MAX_NESTING {
        return false;
    }
    let (words, inner) = as_words(command);
    found.push((command, words));
    inner.into_iter().all(|held| collect(held, depth + 1, found))
}

/// The program in a `target/debug` folder that a command line copies there, moves or deletes; [`NOT_READ`] where its
/// commands nest too deep to tell.
pub fn written_program(command: &str) -> Option<String> {
    let mut found = Vec::new();
    if !collect(command, 0, &mut found) {
        return Some(NOT_READ.to_string());
    }
    // A pipe inside `$( … )` would end the `cp` around it before its last path.
    found.iter().find_map(|(text, words)| match text == words {
        true => written_by(text, &["rm", "mv", "cp"]),
        false => written_by(text, &["rm", "mv"]).or_else(|| written_by(words, &["cp"])),
    })
}

fn written_by(command: &str, tools: &[&str]) -> Option<String> {
    let mut folder = String::new();
    command_leads(&without_data_segment_arguments(command)).into_iter().find_map(|lead| {
        let names = lead.args.iter().take_while(|word| !word.contains(['<', '>'])).filter(|word| !word.starts_with('-'));
        let names = names.map(|word| word.trim_matches(['"', '\'', ')']));
        if lead.tool == "cd" {
            folder = names.last().map_or_else(String::new, |to| below(&folder, to));
            return None;
        }
        if !tools.contains(&lead.tool.as_str()) {
            return None;
        }
        let paths: Vec<String> = names.map(|name| if BUILD_FOLDER.is_match(name) { name.to_string() } else { below(&folder, name) }).collect();
        // A copy leaves its source as it was.
        let written = if lead.tool == "cp" { paths.last().map_or(&[][..], std::slice::from_ref) } else { &paths[..] };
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
    use super::{written_program, MAX_NESTING, NOT_READ};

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

    /// A command whose output names the source ends no `cp`, whatever it is piped through.
    #[test]
    fn a_source_that_a_command_finds_is_not_taken_for_the_place_it_goes_to() {
        for command in [
            "cp $(ls -t target/debug/deps/a-*.exe | head -1) target/run/a.exe",
            "cp \"$(ls -t target/debug/deps/a-*.exe | head -1)\" target/run/a.exe && target/run/a.exe",
            "builds --run \"cargo test -p a --lib --no-run && cp \\$(ls -t target/debug/deps/a-*.exe | head -1) target/run/a.exe && sh t.sh\" --out target/o.txt | tail -6",
            "cp $(ls $(echo target/debug)/a.exe | head -1) target/run/a.exe",
        ] {
            assert_eq!(written_program(command), None, "{command}");
        }
        for (command, path) in [
            ("cp $(ls -t target/debug/deps/a-*.exe | head -1) target/debug/deps/a-first.exe", "target/debug/deps/a-first.exe"),
            ("cp $(ls target/release/*.exe | head -1) target/debug/", "target/debug/"),
            ("rm $(ls -t target/debug/deps/a-*.exe | tail -3)", "target/debug/deps/a-*.exe"),
            ("mv $(ls -t target/debug/deps/a-*.exe | head -1) target/run/a.exe", "target/debug/deps/a-*.exe"),
            ("x=$(cp target/run/a.exe target/debug/a.exe)", "target/debug/a.exe"),
            ("exe=$(ls target/debug/deps/a-*.exe | head -1); cp \"$exe\" target/debug/deps/b.exe", "target/debug/deps/b.exe"),
        ] {
            assert_eq!(written_program(command).as_deref(), Some(path), "{command}");
        }
    }

    /// The check runs inside the hook service, where a stack that runs over takes every check down with it.
    #[test]
    fn commands_nested_past_reading_count_as_a_write_and_break_nothing() {
        const MANY: usize = 20_000;
        let judged = |command: String| {
            let small_stack = std::thread::Builder::new().stack_size(1 << 20);
            small_stack.spawn(move || written_program(&command)).expect("a thread").join().expect("judged")
        };
        let nested = |deep: usize, inside: &str| format!("{}{inside}{}", "echo $(".repeat(deep), ")".repeat(deep));
        assert_eq!(judged(nested(MANY, "ls a.exe")).as_deref(), Some(NOT_READ));
        assert_eq!(judged(nested(MAX_NESTING + 1, "cp a.exe target/debug/a.exe")).as_deref(), Some(NOT_READ));
        assert_eq!(judged(nested(MAX_NESTING, "cp a.exe target/debug/a.exe")).as_deref(), Some("target/debug/a.exe"));
        assert_eq!(judged(nested(MAX_NESTING, "ls a.exe")), None);
        assert_eq!(judged(nested(MANY, "ls")), None);
        judged(format!("{}a.exe", "echo $(".repeat(MANY)));
        judged(format!("echo {}a.exe", "$(ls) ".repeat(MANY)));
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
