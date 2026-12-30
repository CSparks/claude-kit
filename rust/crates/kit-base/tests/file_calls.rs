//! Every call that opens, lists or asks for a file in the crates of the checks and of the kit's commands, against the list
//! of the places that may make one (`file_calls.txt`, each group with its reason). A path that comes from outside text (a
//! tool's input, a prompt, a transcript, a command line, a file of a checkout) goes through `kit_base::local_path` or
//! `kit_base::local_files`; a call anywhere else is one more than the list holds and fails here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

const LIST: &str = include_str!("file_calls.txt");
/// `std::fs`, and the questions `Path` puts to the disk.
const CALL: &str = r"\bfs::(?:read|read_to_string|read_dir|read_link|metadata|symlink_metadata|canonicalize|exists|copy|write|rename|remove_\w+|create_dir\w*)\b|\bFile::(?:open|create|options)\b|\bOpenOptions::new\b|\.(?:exists|try_exists|canonicalize|read_dir|read_link)\(\)|\bPath::new\(.*\)\.(?:is_file|is_dir|metadata|symlink_metadata)\(\)";

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder").to_path_buf()
}

fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source folder").flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if name.contains("test") {
            continue;
        }
        if path.is_dir() {
            sources(&path, into);
        } else if name.ends_with(".rs") {
            into.push(path);
        }
    }
}

/// The source without its comments and without the test module at its end.
fn live(text: &str) -> impl Iterator<Item = &str> {
    let end = text.find("\n#[cfg(test)]\nmod ").unwrap_or(text.len());
    text[..end].lines().filter(|line| !line.trim_start().starts_with("//"))
}

/// Calls per file, `crate/src/file.rs`.
fn counted() -> BTreeMap<String, usize> {
    let call = Regex::new(CALL).expect("a fixed pattern");
    let mut files = Vec::new();
    for entry in fs::read_dir(crates()).expect("the crates").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if (name.starts_with("hook-") || name.starts_with("kit-") || name == "tree-changes") && entry.path().join("src").is_dir() {
            sources(&entry.path().join("src"), &mut files);
        }
    }
    let count = |file: &PathBuf| live(&fs::read_to_string(file).expect("a source")).map(|line| call.find_iter(line).count()).sum();
    let name = |file: &PathBuf| file.strip_prefix(crates()).expect("below the crates").to_string_lossy().replace('\\', "/");
    files.iter().map(|file| (name(file), count(file))).filter(|(_, calls)| *calls > 0).collect()
}

/// The entries of the list: a file or a whole crate (`kit-build/`) and the most calls it may hold. A line that starts with
/// `#` gives the reason of the entries below it.
fn allowed() -> Vec<(&'static str, usize)> {
    let mut entries = Vec::new();
    let mut has_reason = false;
    for line in LIST.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with('#') {
            has_reason = true;
            continue;
        }
        assert!(has_reason, "{line} stands under no reason");
        let (place, most) = line.rsplit_once(' ').expect("a place and a number");
        entries.push((place, most.parse().expect("a number")));
    }
    entries
}

#[test]
fn no_check_and_no_command_opens_a_path_past_the_shared_reader() {
    let allowed = allowed();
    let mut held: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unlisted = Vec::new();
    for (file, calls) in &counted() {
        let place = allowed.iter().map(|(place, _)| *place).filter(|place| file == place || (place.ends_with('/') && file.starts_with(place))).max_by_key(|place| place.len());
        match place {
            Some(place) => *held.entry(place).or_default() += calls,
            None => unlisted.push(format!("{file} {calls}")),
        }
    }
    let over = allowed.iter().filter(|(place, most)| held.get(place).is_some_and(|calls| calls > most));
    let over: Vec<String> = over.map(|(place, most)| format!("{place} holds {} calls, {most} are listed", held[place])).collect();
    let gone: Vec<&str> = allowed.iter().map(|(place, _)| *place).filter(|place| !held.contains_key(place)).collect();
    assert!(
        unlisted.is_empty() && over.is_empty() && gone.is_empty(),
        "A path from outside text is opened through kit_base::local_files or LocalPath. Any other goes into tests/file_calls.txt under its reason.\nnot listed:\n{}\nmore than listed:\n{}\nlisted and gone:\n{}",
        unlisted.join("\n"),
        over.join("\n"),
        gone.join("\n")
    );
}

#[test]
fn the_pattern_finds_the_calls_it_is_for() {
    let call = Regex::new(CALL).expect("a fixed pattern");
    for line in ["std::fs::read(file)", "File::open(path)?", "Path::new(&at).exists()", "Path::new(&join(&[a, \"b\"])).is_dir()", "at.canonicalize()", "fs::OpenOptions::new()", "path.join(\"x\").exists()"] {
        assert!(call.is_match(line), "{line}");
    }
    for line in ["local_files::read(file)", "meta.is_dir()", "LocalPath::full(path)", "local_files::exists(path)"] {
        assert!(!call.is_match(line), "{line}");
    }
    assert_eq!(live("fs::read(a);\n// fs::read(b)\n\n#[cfg(test)]\nmod tests {\nfs::read(c)").count(), 1);
}
