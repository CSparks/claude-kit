//! An edit whose new lines name a constant or a type that its file neither declares nor imports: no build of the crate
//! passes until the import follows (KIT-T2653).
//!
//! Only what the text alone shows is told. A file with a glob import, an `include!` or a macro of its own can get the name
//! from there, and an inline module has names of its own, so none of them is judged.

use std::collections::HashSet;

use hook_core::Call;
use kit_base::local_path::LocalPath;
use kit_base::paths;
use kit_broker::rust_modules::code_only;
use kit_store::exclusions::path_excluded;
use kit_store::subagent_transcript::message_edits;
use serde_json::Value;

use crate::unchecked::change;
use crate::CHECK_ID;

/// The types every file has without an import.
const PRELUDE: &[&str] = &[
    "AsMut", "AsRef", "Box", "Clone", "Copy", "Default", "DoubleEndedIterator", "Drop", "Eq", "Err", "ExactSizeIterator", "Extend", "Fn", "FnMut",
    "FnOnce", "From", "FromIterator", "Into", "IntoIterator", "Iterator", "None", "Ok", "Option", "Ord", "PartialEq", "PartialOrd", "Result", "Self",
    "Send", "Sized", "Some", "String", "Sync", "ToOwned", "ToString", "TryFrom", "TryInto", "Unpin", "Vec",
];
/// A word of capitals this short is as likely a type parameter.
const SHORTEST_CONSTANT: usize = 3;
const DECLARES: &[&str] = &["struct", "enum", "union", "type", "trait", "const", "static", "mut", "mod"];
/// Words with a list of type parameters behind them, or behind the name that follows them.
const TAKES_PARAMETERS: &[&str] = &["impl", "fn", "struct", "enum", "union", "type", "trait"];
const BEFORE_A_TYPE: &[&str] = &["for", "dyn", "impl", "as"];

/// The words and marks of a source text, comments and strings aside; `::`, `->` and `=>` are one mark each.
fn tokens(code: &str) -> Vec<&str> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut rest = code.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = if is_word(first) {
            rest.find(|c| !is_word(c)).unwrap_or(rest.len())
        } else if ["::", "->", "=>"].iter().any(|mark| rest.starts_with(mark)) {
            2
        } else {
            first.len_utf8()
        };
        found.push(&rest[..length]);
        rest = rest[length..].trim_start();
    }
    found
}

/// `tokens` without the inline modules.
fn outside_modules<'a>(tokens: &[&'a str]) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        if tokens[at] == "mod" && tokens.get(at + 2) == Some(&"{") {
            let mut depth = 0usize;
            at += 2;
            while at < tokens.len() {
                match tokens[at] {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    _ => {}
                }
                at += 1;
                if depth == 0 {
                    break;
                }
            }
        } else {
            found.push(tokens[at]);
            at += 1;
        }
    }
    found
}

/// The type parameters of the list that opens at `open`.
fn parameters<'a>(tokens: &[&'a str], open: usize) -> impl Iterator<Item = &'a str> {
    let mut depth = 0usize;
    let mut found = Vec::new();
    for at in open..tokens.len() {
        match tokens[at] {
            "<" | "(" | "[" => depth += 1,
            ">" | ")" | "]" => depth -= 1,
            word if depth == 1 && matches!(tokens[at - 1], "<" | ",") => found.push(word),
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    found.into_iter()
}

/// The variants of the enum whose keyword stands at `at`.
fn variants<'a>(tokens: &[&'a str], at: usize) -> impl Iterator<Item = &'a str> {
    let open = tokens[at..].iter().position(|token| *token == "{").map_or(tokens.len(), |found| at + found);
    let mut depth = 0usize;
    let mut found = Vec::new();
    for at in open..tokens.len() {
        match tokens[at] {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth -= 1,
            word if depth == 1 && matches!(tokens[at - 1], "{" | "," | "]") => found.push(word),
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    found.into_iter()
}

/// The names the file declares, imports or hands to a macro that may declare them; None when a glob, an `include!` or a macro
/// of its own can bring in any other.
fn bound<'a>(tokens: &[&'a str]) -> Option<HashSet<&'a str>> {
    let mut found = HashSet::new();
    let mut at = 0;
    while at < tokens.len() {
        let after = |by: usize| tokens.get(at + by).copied().unwrap_or("");
        match tokens[at] {
            "include" | "macro_rules" if after(1) == "!" => return None,
            "use" => {
                while at < tokens.len() && tokens[at] != ";" {
                    if tokens[at] == "*" {
                        return None;
                    }
                    found.insert(tokens[at]);
                    at += 1;
                }
                continue;
            }
            "!" if matches!(after(1), "(" | "{" | "[") => {
                found.insert(after(2));
            }
            word => {
                if DECLARES.contains(&word) {
                    found.insert(after(1));
                }
                if word == "enum" {
                    found.extend(variants(tokens, at));
                }
                if TAKES_PARAMETERS.contains(&word) {
                    let list = if word == "impl" { 1 } else { 2 };
                    if after(list) == "<" {
                        found.extend(parameters(tokens, at + list));
                    }
                }
            }
        }
        at += 1;
    }
    Some(found)
}

fn is_constant(word: &str) -> bool {
    word.len() >= SHORTEST_CONSTANT && word.starts_with(|c: char| c.is_ascii_uppercase()) && !word.contains(|c: char| c.is_lowercase())
}

fn is_type(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_uppercase()) && word.contains(|c: char| c.is_lowercase()) && !PRELUDE.contains(&word)
}

/// The names in `put` that `before` does not hold and that `now`, the file as it stands, uses without having them.
pub fn unbound(before: &str, put: &str, now: &str) -> Vec<String> {
    let (put, before) = (code_only(put), code_only(before));
    let before: HashSet<&str> = tokens(&before).into_iter().collect();
    let new: HashSet<&str> = tokens(&put).into_iter().filter(|word| (is_constant(word) || is_type(word)) && !before.contains(word)).collect();
    if new.is_empty() {
        return Vec::new();
    }
    let now = code_only(now);
    let now = outside_modules(&tokens(&now));
    let Some(bound) = bound(&now) else { return Vec::new() };
    let mut found = Vec::new();
    for (at, word) in now.iter().enumerate().filter(|(_, word)| new.contains(*word) && !bound.contains(*word)) {
        let earlier = if at == 0 { "" } else { now[at - 1] };
        let next = now.get(at + 1).copied().unwrap_or("");
        let used = match earlier {
            "::" | "." | "$" | "#" => false,
            // `Iterator<Item = u8>` names what the trait declares.
            "<" | "," if next == "=" => false,
            _ if is_constant(word) => true,
            _ => next == "::" || matches!(earlier, ":" | "->" | "&" | "<") || BEFORE_A_TYPE.contains(&earlier),
        };
        if used && !found.iter().any(|named| named == word) {
            found.push((*word).to_string());
        }
    }
    found
}

/// The note for an edit whose import is neither in the file nor in a later edit of its message.
pub(crate) fn note(call: &Call) -> Option<String> {
    let change = change(call)?;
    let file = call.payload.tool_input().get("file_path")?.as_str().filter(|file| file.ends_with(".rs"))?;
    let local = LocalPath::of(file, &call.cwd).filter(LocalPath::stays_local)?;
    let mut missing = unbound(change.before, change.put, &local.read_text().ok()?);
    if missing.is_empty() {
        return None;
    }
    let root = paths::git_root_of_file(local.as_str(), &call.env);
    if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, local.as_str()) {
        return None;
    }
    let later = message_edits(&call.transcript(), call.payload.tool_use_id()).map(|message| message.later).unwrap_or_default();
    let same_file = |input: &&serde_json::Map<String, Value>| {
        let named = input.get("file_path").and_then(Value::as_str).unwrap_or("");
        named.replace('\\', "/").eq_ignore_ascii_case(&file.replace('\\', "/"))
    };
    let coming: Vec<&str> = later.iter().filter(same_file).filter_map(|input| input.get("new_string").or_else(|| input.get("content"))?.as_str()).collect();
    missing.retain(|name| !coming.iter().any(|text| text.contains(name.as_str())));
    (!missing.is_empty()).then(|| {
        format!(
            "{file} now names {}, which it neither declares nor imports, so no build of its crate passes. Send the import now, \
             before anything else. When a batch was refused, send all of it again, the import first (KIT-T2653).",
            missing.join(", ")
        )
    })
}
