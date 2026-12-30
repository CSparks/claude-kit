//! An edit that takes a top-level item of a crate away while the crate still names it leaves every other writer's build
//! broken until the last use follows (KIT-T2547). It is refused with the places, so the uses move first.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, dirname, join, Style};
use kit_base::local_path::LocalPath;
use regex::Regex;
use serde_json::{Map, Value};

use crate::foreign_paths::Foreign;
use crate::local_names::without_local;

pub(crate) const MANIFEST: &str = "Cargo.toml";
/// Where a crate's own sources are; a folder below the crate with a manifest of its own is another crate.
const SOURCE_PLACES: &[&str] = &["src", "tests", "examples", "benches", "build.rs"];
const MOST_PLACES: usize = 12;
/// The order of edits that passes, told where the other one was just refused (KIT-T2563).
const WHAT_WORKS: &str = "In one file: one Edit that covers the definition and every use.\n\
Across files, or uses far apart: 1. add the new item and keep the old, 2. move the uses, 3. take the old away last.";

static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(pub(?:\([^)\n]*\))?[ \t]+)?(?:(?:(?:const|async|unsafe)[ \t]+)*(fn)|const|static(?:[ \t]+mut)?|struct|enum|type|trait)[ \t]+([A-Za-z_]\w*)")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static ENUM_OPENS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?enum\s+\w+[^;]*$").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));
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

/// Those of `items` that `text` neither declares nor brings in by a `use`, under their name. An ordinary edit takes nothing
/// away, and then no more than the declarations of `text` is looked for.
fn missing_from(text: &str, mut items: Vec<Item>) -> Vec<Item> {
    let there: BTreeSet<String> = declared(text).into_iter().map(|item| item.name).collect();
    let imports = |name: &str| {
        let pattern = Regex::new(&format!(r"(?m)^[ \t]*(?:pub(?:\([^)\n]*\))?[ \t]+)?use\b[^;]*\b{name}\b"));
        text.contains(name) && pattern.is_ok_and(|pattern| pattern.is_match(text))
    };
    items.retain(|item| !there.contains(&item.name) && !imports(&item.name));
    items
}

/// Whether a `use` takes `name` from outside this crate: every mention in that file is then the other crate's.
fn from_elsewhere(text: &str, name: &str) -> bool {
    let imported = Regex::new(&format!(r"(?m)^[ \t]*(?:pub(?:\([^)\n]*\))?[ \t]+)?use[ \t]+(?::{{2}})?(\w+)::[^;]*\b{name}\b"));
    imported.is_ok_and(|pattern| pattern.captures_iter(text).any(|found| !["crate", "self", "super"].contains(&&found[1])))
}

/// Whether `text` defines a function or method `name`, at any depth.
fn defines_fn(text: &str, name: &str) -> bool {
    text.contains(name) && Regex::new(&format!(r"\bfn[ \t]+{name}\b")).is_ok_and(|pattern| pattern.is_match(text))
}

/// The numbers of the lines that name `item`, comments, strings, enum variants, definitions and local names of the same
/// spelling and paths into another crate aside. `redefined`: the name is still some method's or nested function's, so a bare
/// value of it counts too.
fn uses(text: &str, item: &Item, redefined: bool, foreign: &Foreign) -> Vec<usize> {
    let name = &item.name;
    // Most sources name it nowhere, and every pattern below is compiled anew for each.
    if !text.contains(name.as_str()) {
        return Vec::new();
    }
    // A function is called, pathed or imported; a bare word of its name is as likely a local of the same spelling.
    // With a method taking the name over, such a word passed as a value cannot be told from a local, and counts.
    let value = match redefined {
        true => format!(r"|(?:^|[(,=\[{{&*|}}]|[^:]:|=>|\breturn\b|\belse\b)\s*{name}\s*(?:[),;\]{{}}]|\bas\b|$)"),
        false => String::new(),
    };
    let pattern = if item.function {
        format!(r"(?:^|[^.\w]){name}\s*(?:\(|::<)|::{name}\b|^\s*(?:pub\s+)?use\b.*\b{name}\b{value}")
    } else {
        format!(r"\b{name}\b")
    };
    // `fn name(` declares another function, never a call of this one.
    let declaring = format!(r"\bfn[ \t]+{name}\b");
    // `Kind::Name` names what a type holds, and a line of an enum's body that opens with the name declares a variant.
    let held = format!(r"\b[A-Z]\w*[a-z]\w*::{name}\b");
    let variant = format!(r"^\s+{name}\s*(?:[,({{=]|$)");
    let (Ok(pattern), Ok(held), Ok(variant), Ok(declaring)) = (Regex::new(&pattern), Regex::new(&held), Regex::new(&variant), Regex::new(&declaring)) else { return Vec::new() };
    let mut body = false;
    let mut found = Vec::new();
    let text = without_local(&foreign.written_over(text, name), name, item.function);
    for (at, line) in text.lines().enumerate() {
        let code = NOT_CODE.replace_all(line, "");
        body = (body && !line.starts_with('}')) || ENUM_OPENS.is_match(&code);
        let said = held.replace_all(&code, "");
        let said = if item.function { declaring.replace_all(&said, "") } else { said };
        if !(body && variant.is_match(&code)) && pattern.is_match(&said) {
            found.push(at + 1);
        }
    }
    found
}

/// The sources at or below `path`, which holds no manifest of its own.
fn sources(path: LocalPath, is_dir: bool, out: &mut Vec<LocalPath>) {
    if !is_dir {
        if path.name().ends_with(".rs") {
            out.push(path);
        }
        return;
    }
    if path.join(MANIFEST).is_some_and(|manifest| manifest.exists()) {
        return;
    }
    let Ok(entries) = path.entries() else { return };
    for entry in entries {
        let Some(below) = entry.file_name().to_str().and_then(|name| path.join(name)) else { continue };
        let is_dir = entry.file_type().is_ok_and(|kind| if kind.is_symlink() { below.is_dir() } else { kind.is_dir() });
        sources(below, is_dir, out);
    }
}

pub(crate) fn crate_root(file: &str) -> Option<String> {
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

/// The sources a message leaves, by path in lower case with forward slashes: `next` for `file`, and each file a later edit
/// changes as they leave it. An edit that would fail changes nothing.
fn left_by(file: &str, next: String, later: &[(LocalPath, Map<String, Value>)]) -> BTreeMap<String, (String, String)> {
    let key = |path: &str| path.replace('\\', "/").to_lowercase();
    let mut left = BTreeMap::from([(key(file), (file.replace('\\', "/"), next))]);
    for (named, input) in later {
        let path = named.as_str();
        let held = left.get(&key(path)).map(|(_, text)| text.clone());
        let before = held.or_else(|| named.read_text().ok().map(|text| text.replace('\r', ""))).unwrap_or_default();
        let old = input.get("old_string").and_then(Value::as_str).map(|old| old.replace('\r', "")).filter(|old| !old.is_empty());
        let every = input.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
        let lands = every || old.is_none_or(|old| before.matches(&old).count() == 1);
        if let Some(text) = after(&before, input).filter(|_| lands) {
            left.insert(key(path), (path.replace('\\', "/"), text));
        }
    }
    left
}

/// The refusal of a call that takes an item away from under its uses, once the `later` edits of its message are in too.
pub(crate) fn refusal(file: &LocalPath, input: &Map<String, Value>, later: impl FnOnce() -> Vec<(LocalPath, Map<String, Value>)>, check_id: &str) -> Option<String> {
    let before = file.read_text().ok()?.replace('\r', "");
    let file = file.as_str();
    let next = after(&before, input)?;
    let gone = missing_from(&next, declared(&before).into_iter().collect());
    if gone.is_empty() {
        return None;
    }
    let root = crate_root(file)?.replace('\\', "/");
    let later = later();
    let mut left = left_by(file, next, &later);
    let (file, next) = left.remove(&file.replace('\\', "/").to_lowercase())?;
    let gone = missing_from(&next, gone);
    let mut others = Vec::new();
    for place in SOURCE_PLACES.iter().filter_map(|place| LocalPath::of(place, &root)) {
        let is_dir = place.is_dir();
        sources(place, is_dir, &mut others);
    }
    let below = format!("{}/", root.to_lowercase());
    let mut others: Vec<(String, String)> = others
        .into_iter()
        .map(|source| (jspath::slashed(source.as_str()), source))
        .filter(|(path, _)| !path.eq_ignore_ascii_case(&file) && !left.contains_key(&path.to_lowercase()))
        .filter_map(|(path, source)| Some((path, source.read_text().ok()?)))
        .collect();
    others.extend(left.into_iter().filter(|(key, _)| key.starts_with(&below) && key.ends_with(".rs")).map(|(_, one)| one));
    others.sort();
    let relative = |path: &str| path.get(root.len() + 1..).unwrap_or(path).to_string();
    let foreign = Foreign::of(&root);
    let mut places = Vec::new();
    for item in gone {
        // Declared elsewhere in the crate: it moved.
        if others.iter().any(|(_, text)| declared(text).iter().any(|other| other.name == item.name)) {
            continue;
        }
        let redefined = item.function && std::iter::once(&next).chain(others.iter().map(|(_, text)| text)).any(|text| defines_fn(text, &item.name));
        let own = uses(&next, &item, redefined, &foreign).into_iter().map(|line| format!("  {}: {}:{line} (as this edit leaves it)", item.name, relative(&file)));
        places.extend(own);
        for (path, text) in others.iter().filter(|(_, text)| item.public && text.contains(&item.name) && !from_elsewhere(text, &item.name)) {
            places.extend(uses(text, &item, redefined, &foreign).into_iter().map(|line| format!("  {}: {}:{line}", item.name, relative(path))));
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
    let counted = match later.len() {
        0 => "No later edit of this message was seen, so the uses it may still move did not count.".to_string(),
        seen => format!("The {seen} later edit(s) seen of this message are counted in: these uses are left after all of them."),
    };
    Some(format!(
        "BLOCKED: this edit takes away what the crate still names, so every writer's build would fail until the last use follows (check-id {check_id}, KIT-T2547).\n{}\n{counted}\n{WHAT_WORKS}",
        places.join("\n")
    ))
}
