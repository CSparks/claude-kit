//! One process answers every session, so a hook crate reads its session from the call and never from the process.

use std::fs;
use std::path::{Path, PathBuf};

/// `Command::new` starts a program its budget does not count: a hook uses `kit_base::exec` or `kit_base::runner`.
const FORBIDDEN: &[&str] = &[
    "Command::new",
    "env::var",
    "env::vars",
    "env::current_dir",
    "env::temp_dir",
    "set_current_dir",
    "env::set_var",
    "process::exit",
    "Env::from_process",
    "Clock::system",
];
/// The entry point, the core's own test kit and the comparison tool.
const NOT_HOOKS: [&str; 3] = ["hook-service", "hook-core", "hook-parity"];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") && !path.file_stem().is_some_and(|stem| stem.to_string_lossy().contains("test")) {
            found.push(path);
        }
    }
}

fn uses(text: &str) -> Vec<&'static str> {
    let code = text.split("#[cfg(test)]").next().unwrap_or("");
    let code: String = code.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    FORBIDDEN.iter().copied().filter(|word| code.contains(word)).collect()
}

#[test]
fn a_hook_crate_never_reads_or_changes_the_process() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in fs::read_dir(crates).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("hook-") && !NOT_HOOKS.contains(&name.as_str()) {
            sources(&entry.path().join("src"), &mut files);
        }
    }
    assert!(!files.is_empty());
    let bad: Vec<String> = files
        .iter()
        .flat_map(|file| uses(&fs::read_to_string(file).unwrap_or_default()).into_iter().map(move |word| format!("{}: {word}", file.display())))
        .collect();
    assert!(bad.is_empty(), "take these from the call, and start programs with kit-base:\n{}", bad.join("\n"));
}

#[test]
fn the_search_sees_a_use_and_skips_comments_and_tests() {
    assert_eq!(uses("let x = std::env::var(\"X\");"), ["env::var"]);
    assert!(uses("// env::var is not allowed\nfn f() {}\n#[cfg(test)]\nmod t { use std::env::var; }").is_empty());
}
