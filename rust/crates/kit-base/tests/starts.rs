//! Routine usage of the kit opens no window (KIT-D251): the kit's own source starts programs through `kit_base::start`, its
//! scripts with `windowsHide: true`. This reads the kit's source only; what another app, a game or an agent opens is no
//! matter of this test.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

const SHARED_START: &str = "rust/crates/kit-base/src/start.rs";
/// Sets the flag that keeps the window away itself.
const HIDES_ITSELF: &str = "rust/crates/kit-publish/src/children.rs";
/// Compares the new hooks with the old ones and runs in tests alone.
const TEST_CRATE: &str = "hook-parity";
const RUST_START: &str = r"\bCommand::new\(|\bcreation_flags\(|\bDETACHED_PROCESS\b|\bCREATE_NEW_CONSOLE\b|\bAllocConsole\b";

const SCRIPT_FOLDERS: [&str; 4] = ["bin", "hooks", "scripts", "server"];
/// A file or folder of tests has one of these in its name.
const OF_TESTS: [&str; 7] = [".test.", "fixture", "harness", "legacy", "acceptance", "testkit", "node_modules"];
/// Starts the program a project built, whose window is the project's own: hidden, a game would not show.
const PROJECT_PROGRAM: &str = "scripts/broker/test-exe-child.mjs";
/// Programs Windows does not have.
const NOT_ON_WINDOWS: [&str; 5] = ["'launchctl'", "'perl'", "'pgrep'", "'pkill'", "'ps'"];

static SCRIPT_START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^.\w])(?:spawnSync|spawn|execFileSync|execFile|execSync|fork)\(").expect("a fixed pattern"));
static HIDDEN_OPTIONS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bconst (\w+) = \{[^;]*\bwindowsHide: true").expect("a fixed pattern"));

fn kit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).expect("the kit").to_path_buf()
}

/// The files below `dir` with `ending`, each as its path from the kit, but for names `skipped` tells.
fn files(dir: &Path, ending: &str, skipped: fn(&str) -> bool, into: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("a source folder").flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if skipped(&name) {
            continue;
        }
        if path.is_dir() {
            files(&path, ending, skipped, into);
        } else if name.ends_with(ending) {
            into.push(path.strip_prefix(kit()).expect("below the kit").to_string_lossy().replace('\\', "/"));
        }
    }
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

/// The lines of a Rust source that start a program, without comments and the test module at its end.
fn rust_starts(text: &str) -> Vec<usize> {
    let start = Regex::new(RUST_START).expect("a fixed pattern");
    let end = text.find("#[cfg(test)]\nmod ").unwrap_or(text.len());
    let lines = text[..end].lines().enumerate();
    lines.filter(|(_, line)| !is_comment(line) && start.is_match(line)).map(|(at, _)| at + 1).collect()
}

/// The files of the modules that `file` declares for its tests alone.
fn test_modules(file: &str) -> Vec<String> {
    let declared = Regex::new(r"#\[cfg\(test\)\]\n(?:pub(?:\(\w+\))? )?mod (\w+);").expect("a fixed pattern");
    let text = fs::read_to_string(kit().join(file)).expect("a source").replace("\r\n", "\n");
    let (folder, name) = file.rsplit_once('/').expect("a file in a folder");
    let folder = if ["lib.rs", "main.rs", "mod.rs"].contains(&name) { folder } else { file.trim_end_matches(".rs") };
    declared.captures_iter(&text).map(|found| format!("{folder}/{}.rs", &found[1])).collect()
}

/// The call that opens at the parenthesis `open`, to its closing one. A parenthesis in a text of the call would end it
/// wrongly; none of the kit's calls has a lone one.
fn call(text: &str, open: usize) -> &str {
    let mut depth = 0;
    for (at, letter) in text[open..].char_indices() {
        match letter {
            '(' => depth += 1,
            ')' if depth == 1 => return &text[open..=open + at],
            ')' => depth -= 1,
            _ => {}
        }
    }
    &text[open..]
}

/// The lines of a script that start a program and do not keep its window away.
fn script_starts(text: &str) -> Vec<usize> {
    if !text.contains("child_process") {
        return Vec::new();
    }
    let named: Vec<&str> = HIDDEN_OPTIONS.captures_iter(text).filter_map(|found| found.get(1)).map(|name| name.as_str()).collect();
    let is_hidden = |call: &str| {
        let ends_with = |name: &&str| call.trim_end_matches(')').ends_with(*name) || call.contains(&format!("...{name}"));
        call.contains("windowsHide: true") || call.contains("CHILD_OPTIONS") || named.iter().any(ends_with) || NOT_ON_WINDOWS.iter().any(|name| call[1..].starts_with(name))
    };
    let starts = SCRIPT_START.find_iter(text).filter(|found| {
        let line = &text[text[..found.end()].rfind('\n').map_or(0, |at| at + 1)..found.end()];
        !line.contains("//") && !line.contains("function ") && !is_hidden(call(text, found.end() - 1))
    });
    starts.map(|found| text[..found.end()].lines().count()).collect()
}

fn listed(files: &[String], starts: fn(&str) -> Vec<usize>) -> Vec<String> {
    let of = |file: &String| {
        let text = fs::read_to_string(kit().join(file)).expect("a source").replace("\r\n", "\n");
        starts(&text).into_iter().map(|line| format!("{file}:{line}")).collect::<Vec<_>>()
    };
    files.iter().flat_map(of).collect()
}

#[test]
fn every_program_of_the_kit_starts_through_the_shared_start() {
    let mut sources = Vec::new();
    for entry in fs::read_dir(kit().join("rust/crates")).expect("the crates").flatten() {
        if entry.path().join("src").is_dir() && entry.file_name() != TEST_CRATE {
            files(&entry.path().join("src"), ".rs", |name| name.contains("test"), &mut sources);
        }
    }
    assert!(sources.iter().any(|file| file == SHARED_START));
    let tests: Vec<String> = sources.iter().flat_map(|file| test_modules(file)).collect();
    sources.retain(|file| file != SHARED_START && file != HIDES_ITSELF && !tests.contains(file));
    let other = listed(&sources, rust_starts);
    assert!(other.is_empty(), "start it with kit_base::start::hidden or in_this_console, so the kit opens no window:\n{}", other.join("\n"));
}

#[test]
fn every_script_of_the_kit_keeps_the_window_of_what_it_starts_away() {
    let mut scripts = Vec::new();
    for folder in SCRIPT_FOLDERS {
        files(&kit().join(folder), ".mjs", |name| OF_TESTS.iter().any(|word| name.contains(word)), &mut scripts);
    }
    assert!(scripts.iter().any(|file| file == PROJECT_PROGRAM));
    scripts.retain(|file| file != PROJECT_PROGRAM);
    let open = listed(&scripts, script_starts);
    assert!(open.is_empty(), "add `windowsHide: true` to the options, so the kit opens no window:\n{}", open.join("\n"));
}

#[test]
fn the_reading_finds_the_starts_it_is_for() {
    assert_eq!(rust_starts("let a = Command::new(x);\n// Command::new(y)\nhidden(x)\n#[cfg(test)]\nmod tests {\nCommand::new(z)"), [1]);
    let script = |body: &str| script_starts(&format!("import {{ spawn }} from 'node:child_process';\n{body}"));
    assert_eq!(script("spawn('git', f(a), { cwd });"), [2]);
    assert_eq!(script("spawn('git', opts);"), [2]);
    for hidden in ["spawn('git', [], { cwd, windowsHide: true });", "const opts = { windowsHide: true };\nspawn('git', opts);", "spawn('ps', []);", "// spawn('git')", "pattern.exec(a)"] {
        assert!(script(hidden).is_empty(), "{hidden}");
    }
}
