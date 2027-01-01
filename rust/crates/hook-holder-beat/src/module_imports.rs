//! An import that brings a module in and no function of its name: `use super::{front, lean};` in a file that goes on with
//! `front::faces()` (KIT-T2706).

use std::ops::Range;
use std::sync::LazyLock;

use kit_broker::rust_modules::code_only;
use regex::Regex;

use crate::foreign_paths::Foreign;

/// A `use`, with the first name of its path.
static USE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\buse\s+(?:::)?(?P<first>\w+)[^;]*;").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

/// Where the one import of `name` stands that is a module's. None where anything else could have brought the module in, or
/// another file can take the name from here.
fn import(code: &str, name: &str, foreign: &Foreign) -> Option<Range<usize>> {
    let of_name = |before: &str, after: &str| Regex::new(&format!("{before}{name}{after}")).ok();
    let (leaf, mention, pathed, own) =
        (of_name(r"\b", r"\s*[,;}]")?, of_name(r"\b", r"\b")?, of_name(r"[^:\w\s]\s*\b",r"\s*::\s*[A-Za-z_]")?, of_name(r"\bmod\s+", r"\b")?);
    let mut found = Vec::new();
    for import in USE.captures_iter(code) {
        let whole = import.get(0)?;
        if whole.as_str().contains('*') && !foreign.leads_out(code, &import["first"]) {
            return None;
        }
        let named = mention.find_iter(whole.as_str()).count();
        if named == 0 {
            continue;
        }
        // A `pub` before it gives the name on.
        let stands_alone = code[..whole.start()].rsplit('\n').next().is_some_and(|before| before.trim().is_empty());
        let at = leaf.find(whole.as_str()).filter(|_| named == 1 && stands_alone)?;
        found.push(whole.start() + at.start()..whole.start() + at.start() + name.len());
    }
    let is_module = found.len() == 1 && pathed.is_match(code) && !own.is_match(code);
    is_module.then(|| found.remove(0))
}

/// `text` with such an import of `name` written over, each line where it was.
pub(crate) fn without_module(text: &str, name: &str, foreign: &Foreign) -> String {
    let mut out = text.to_string();
    if let Some(at) = import(&code_only(text), name, foreign) {
        out.replace_range(at.clone(), &"_".repeat(at.len()));
    }
    out
}
