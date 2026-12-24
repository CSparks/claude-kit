//! The framework-first rule's shared parts (hooks/lib/framework-first.mjs): a plan or design brief in a repo that uses a
//! framework cites the crate index rows it read.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;

use super::frameworks::Framework;
use crate::js::pattern;
use crate::tickets::gate_tokens::FRAMEWORK_CHECKED;

const EXAMPLE_CRATES: usize = 2;

// A `[key: value]` tag is the brief's own bookkeeping; only a quoted maintainer sentence is prose.
static BRIEF_TAG: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)\[(?!maintainer-words:)[0-9A-Za-z_-]+:[^\]]*\]").expect("the tag pattern compiles")
});

/// The index's absolute path, or None when the framework names none or it is absent.
pub fn crate_index_file(root: &str, framework: &Framework) -> Option<String> {
    let relative = framework.crates.as_deref().filter(|p| !p.is_empty())?;
    let file = jspath::join(Style::native(), &[root, relative]);
    Path::new(&file).exists().then_some(file)
}

/// The crate names the index lists (first backticked cell of a table row), in file order.
pub fn crate_names(file: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let mut names: Vec<String> = Vec::new();
    for found in pattern!(r"(?mR)^\|\s*`([^`]+)`").captures_iter(&String::from_utf8_lossy(&bytes)) {
        if !names.iter().any(|n| n == &found[1]) {
            names.push(found[1].to_string());
        }
    }
    names
}

/// Does `said` (a `[framework-checked: …]` value) name an indexed crate, or say `none apply: <why>`.
pub fn framework_citation_ok(said: &str, names: &[String]) -> bool {
    let value = jstext::trim(said);
    if value.is_empty() {
        return false;
    }
    if pattern!(r"^(?i-u:none apply)(?-u:\b)[:\s-]*\S").is_match(value) || names.is_empty() {
        return true;
    }
    pattern!(r"[^\s,;:()\[\]]+").find_iter(value).any(|word| names.iter().any(|n| n == word.as_str()))
}

/// The orientation block lines, empty when the repo has no index.
pub fn framework_first_section(root: &str, framework: &Framework) -> Vec<String> {
    if crate_index_file(root, framework).is_none() {
        return Vec::new();
    }
    let name = framework.name.as_deref().unwrap_or("null");
    let crates = framework.crates.as_deref().unwrap_or("");
    let form = FRAMEWORK_CHECKED.form;
    vec![
        format!(
            "--- FRAMEWORK FIRST: {name} — a need is met by {name} before the game: read {crates} (crate index) and each candidate crate's surface before proposing any mechanism, and cite them as {form} on a plan, a plan dispatch or a design brief ---"
        ),
        String::new(),
    ]
}

/// The distinct geometry words the brief's prose mentions (lower case), tags cut.
pub fn geometry_words(text: &str) -> Vec<String> {
    let prose = BRIEF_TAG.replace_all(text, " ");
    // Words that name ground, edge or marking geometry, which the framework's road and surface crates already draw.
    let word = pattern!(r"\b(?i-u:kerbs?|curbs?|edges?|borders?|markings?|stripes?|paths?|roads?|junctions?|surfaces?|ground|mesh(?:es)?)\b");
    let mut words: Vec<String> = Vec::new();
    for found in word.find_iter(&prose) {
        let lower = found.as_str().to_ascii_lowercase();
        if !words.contains(&lower) {
            words.push(lower);
        }
    }
    words
}

pub struct FirstMessage<'a> {
    pub subject: &'a str,
    pub framework: &'a Framework,
    pub names: &'a [String],
    pub said: &'a str,
    pub footer: &'a str,
    pub matched: &'a [String],
}

/// The block text; `matched` adds the geometry words and how to find the crate.
pub fn framework_first_message(m: &FirstMessage) -> String {
    let joined = m.names.iter().take(EXAMPLE_CRATES).map(String::as_str).collect::<Vec<_>>().join(", ");
    let examples = if joined.is_empty() { "rg-…" } else { joined.as_str() };
    let name = m.framework.name.as_deref().unwrap_or("null");
    let crates = m.framework.crates.as_deref().unwrap_or("null");
    let mut out = vec![format!(
        "BLOCKED: this {} is for a repo that uses {name}, and the framework already ships crates for most needs ({crates}).",
        m.subject
    )];
    if !m.matched.is_empty() {
        out.push(format!("  matched words: {} (ground, edge and marking geometry is drawn by indexed framework crates)", m.matched.join(", ")));
    }
    out.push(if m.said.is_empty() { "  cited: nothing".to_string() } else { format!("  cited: \"{}\" (no crate of the index named)", m.said) });
    if let Some(first) = m.matched.first() {
        out.push(format!("  find the crate: q code {first} --path {crates} -i   (then q sym <fn> --path <crate> for its surface)"));
    }
    out.extend(
        [
            "",
            "Read the crate index and the surface of each candidate crate (q sym / q code --path <crate>) for EVERY mechanism the plan proposes,",
            "before designing it. A mechanism the framework has is tuned there, never rebuilt in the game; one it lacks goes into the framework first.",
            "",
        ]
        .map(str::to_string),
    );
    out.push(format!("Fix: add [framework-checked: <crate rows or surfaces read, per mechanism, e.g. {examples}>] naming crates of the index, or"));
    out.push("[framework-checked: none apply: <why>] when none does.".to_string());
    out.push(String::new());
    out.push(m.footer.to_string());
    out.join("\n")
}
