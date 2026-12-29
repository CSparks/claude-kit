//! An edit that takes a top-level item of a crate away while the crate still names it leaves every other writer's build
//! broken until the last use follows (KIT-T2547). It is refused with the places, so the uses move first.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{dirname, join, Style};
use regex::Regex;
use serde_json::{Map, Value};

const MANIFEST: &str = "Cargo.toml";
/// Where a crate's own sources are; a folder below the crate with a manifest of its own is another crate.
const SOURCE_PLACES: &[&str] = &["src", "tests", "examples", "benches", "build.rs"];
const MOST_PLACES: usize = 12;

static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(pub(?:\([^)\n]*\))?[ \t]+)?(?:(?:(?:const|async|unsafe)[ \t]+)*(fn)|const|static(?:[ \t]+mut)?|struct|enum|type|trait)[ \t]+([A-Za-z_]\w*)")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static NOT_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|//.*"#).unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    name: String,
    public: bool,
    function: bool,
}

/// The items declared at the margin: what a method or a nested module declares is not another file's to name.
fn declared(text: &str) -> BTreeSet<Item> {
    DECLARATION.captures_iter(text).map(|found| Item { name: found[3].to_string(), public: found.get(1).is_some(), function: found.get(2).is_some() }).collect()
}

/// Declared, or brought in by a `use`, under this name.
fn provides(text: &str, name: &str) -> bool {
    let imported = Regex::new(&format!(r"(?m)^[ \t]*(?:pub(?:\([^)\n]*\))?[ \t]+)?use\b[^;]*\b{name}\b")).map(|pattern| pattern.is_match(text));
    declared(text).iter().any(|item| item.name == name) || imported.unwrap_or(false)
}

/// The numbers of the lines that name `item`, comments and strings aside.
fn uses(text: &str, item: &Item) -> Vec<usize> {
    let name = &item.name;
    // A function is called, pathed or imported; a bare word of its name is as likely a local of the same spelling.
    let pattern = if item.function {
        format!(r"(?:^|[^.\w]){name}\s*(?:\(|::<)|::{name}\b|^\s*(?:pub\s+)?use\b.*\b{name}\b")
    } else {
        format!(r"\b{name}\b")
    };
    let Ok(pattern) = Regex::new(&pattern) else { return Vec::new() };
    text.lines().enumerate().filter(|(_, line)| pattern.is_match(&NOT_CODE.replace_all(line, ""))).map(|(at, _)| at + 1).collect()
}

fn sources(path: &Path, out: &mut Vec<String>) {
    if path.is_dir() {
        if path.join(MANIFEST).exists() {
            return;
        }
        let Ok(entries) = fs::read_dir(path) else { return };
        entries.flatten().for_each(|entry| sources(&entry.path(), out));
    } else if path.extension().is_some_and(|extension| extension == "rs") {
        out.push(path.to_string_lossy().replace('\\', "/"));
    }
}

fn crate_root(file: &str) -> Option<String> {
    let style = Style::native();
    let mut dir = dirname(style, file);
    while !Path::new(&join(style, &[&dir, MANIFEST])).exists() {
        let parent = dirname(style, &dir);
        if parent == dir {
            return None;
        }
        dir = parent;
    }
    Some(dir)
}

/// The file as the call would leave it; None for a call whose result cannot be told.
fn after(before: &str, input: &Map<String, Value>) -> Option<String> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).map(|found| found.replace('\r', ""));
    if let Some(content) = text("content") {
        return Some(content);
    }
    let (old, new) = (text("old_string")?, text("new_string")?);
    if old.is_empty() || !before.contains(&old) {
        return None;
    }
    let every = input.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
    Some(if every { before.replace(&old, &new) } else { before.replacen(&old, &new, 1) })
}

/// The refusal of a call that takes an item away from under its uses.
pub(crate) fn refusal(file: &str, input: &Map<String, Value>, check_id: &str) -> Option<String> {
    let before = fs::read_to_string(file).ok()?.replace('\r', "");
    let next = after(&before, input)?;
    let gone: Vec<Item> = declared(&before).into_iter().filter(|item| !provides(&next, &item.name)).collect();
    if gone.is_empty() {
        return None;
    }
    let root = crate_root(file)?.replace('\\', "/");
    let file = file.replace('\\', "/");
    let mut others = Vec::new();
    SOURCE_PLACES.iter().for_each(|place| sources(&Path::new(&root).join(place), &mut others));
    others.retain(|other| !other.eq_ignore_ascii_case(&file));
    others.sort();
    let others: Vec<(String, String)> = others.into_iter().filter_map(|path| fs::read_to_string(&path).ok().map(|text| (path, text))).collect();
    let relative = |path: &str| path.get(root.len() + 1..).unwrap_or(path).to_string();
    let mut places = Vec::new();
    for item in gone {
        // Declared elsewhere in the crate: it moved.
        if others.iter().any(|(_, text)| declared(text).iter().any(|other| other.name == item.name)) {
            continue;
        }
        let own = uses(&next, &item).into_iter().map(|line| format!("  {}: {}:{line} (as this edit leaves it)", item.name, relative(&file)));
        places.extend(own);
        for (path, text) in others.iter().filter(|_| item.public) {
            places.extend(uses(text, &item).into_iter().map(|line| format!("  {}: {}:{line}", item.name, relative(path))));
        }
    }
    if places.is_empty() {
        return None;
    }
    let more = places.len().saturating_sub(MOST_PLACES);
    places.truncate(MOST_PLACES);
    if more > 0 {
        places.push(format!("  and {more} more"));
    }
    Some(format!(
        "BLOCKED: this edit takes away what the crate still names, so every writer's build would fail until the last use follows (check-id {check_id}, KIT-T2547).\n{}\nMove these uses first and take the item away last, or do both in one Edit.",
        places.join("\n")
    ))
}
