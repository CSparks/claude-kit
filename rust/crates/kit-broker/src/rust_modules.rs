//! The files a chain of `mod name;` declarations reaches from the root files of a build.
//!
//! `mod x;` in a root file, `mod.rs`, `lib.rs` or `main.rs` names `x.rs` or `x/mod.rs` beside it; in any other `y.rs` it
//! names `y/x.rs` or `y/x/mod.rs`; `#[path = "z.rs"] mod x;` names `z.rs` beside the declaring file. Any other path
//! attribute, `include!` or a `mod x;` inside an inline `mod {}` makes a file `unwalkable`.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use kit_base::jspath::{basename, dirname, join, resolve, Style};
use kit_store::tickets::js_text::JS_SPACE;

const MOD_ROOTS: &[&str] = &["mod.rs", "lib.rs", "main.rs"];

fn spaced(source: &str) -> String {
    source.replace("{S}", JS_SPACE)
}

fn fixed(source: &str) -> regex::Regex {
    regex::Regex::new(&spaced(source)).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

pub fn is_rust(name: &str) -> bool {
    name.len() >= 3 && name.as_bytes()[name.len() - 3..].eq_ignore_ascii_case(b".rs")
}

/// A path as two declarations of one file compare.
pub fn norm(path: &str) -> String {
    resolve(Style::native(), path, &[]).to_lowercase()
}

/// The name a `mod` line gives the file.
pub fn module_name(file: &str) -> String {
    let style = Style::native();
    let name = basename(style, file);
    if name.to_lowercase() == "mod.rs" {
        return basename(style, &dirname(style, file)).to_string();
    }
    if is_rust(name) { name[..name.len() - 3].to_string() } else { name.to_string() }
}

/// What a file declares, and whether its layout can be walked.
pub struct Declared {
    pub names: Vec<String>,
    pub placed: Vec<String>,
    pub unwalkable: bool,
}

/// Every comment, string and character of a source text.
static LITERALS: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let pattern = spaced(r##"/\*[\s\S]*?\*/|//[^\n]*|(?<![A-Za-z0-9_])r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[^']+|[^\\'])'"##);
    fancy_regex::Regex::new(&pattern).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// `source` with its comments, strings and characters blanked; every other byte and every line keeps its place.
pub fn code_only(source: &str) -> String {
    let blanked = |found: &fancy_regex::Captures| found[0].bytes().map(|byte| if byte == b'\n' { '\n' } else { ' ' }).collect::<String>();
    LITERALS.replace_all(source, blanked).into_owned()
}

/// The `mod name;` declarations of a source text, and whether any sits inside an inline block.
fn declarations(source: &str) -> (Vec<String>, bool) {
    static DECLARATION: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"(?-u:\b)mod{S}+([A-Za-z_][A-Za-z0-9_]*){S}*(;|\{)"));
    let text = LITERALS.replace_all(source, " ");
    let (mut names, mut nested, mut depth, mut at) = (Vec::new(), false, 0i64, 0);
    for found in DECLARATION.captures_iter(&text) {
        let start = found.get(0).map_or(at, |m| m.start());
        for c in text[at..start].chars() {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
        }
        at = start;
        if &found[2] == ";" {
            names.push(found[1].to_string());
            nested |= depth > 0;
        }
    }
    (names, nested)
}

/// The files `#[path = "..."] mod name;` places, and whether every path attribute of the text is of that plain form.
fn placed_files(source: &str) -> (Vec<String>, bool) {
    static PLAIN: LazyLock<regex::Regex> = LazyLock::new(|| {
        fixed(r#"#\[{S}*path{S}*={S}*"([^"\\]+)"{S}*\]{S}*(?:#\[[^\]]*\]{S}*)*(?:pub(?:{S}*\([^)]*\))?{S}+)?mod{S}+[A-Za-z_][A-Za-z0-9_]*{S}*;"#)
    });
    static ATTRIBUTE: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"#\[{S}*(?:cfg_attr{S}*\([^\]]*)?(?-u:\b)path{S}*="));
    let placed: Vec<String> = PLAIN.captures_iter(source).map(|found| found[1].to_string()).collect();
    let all_plain = ATTRIBUTE.find_iter(source).count() == placed.len();
    (placed, all_plain)
}

pub fn parse(source: &str) -> Declared {
    static INCLUDE: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"(?-u:\b)include!{S}*\("));
    let (names, nested) = declarations(source);
    let (placed, all_plain) = placed_files(source);
    Declared { names, placed, unwalkable: nested || !all_plain || INCLUDE.is_match(source) }
}

/// `source` without the `mod name;` lines directly under a plain `#[cfg(test)]` that begins its line; any other form of the
/// condition stays, as does a line with a comment between the two.
pub fn without_tests(source: &str) -> std::borrow::Cow<'_, str> {
    static TESTS: LazyLock<regex::Regex> = LazyLock::new(|| {
        fixed(r"(?m)^{S}*#\[{S}*cfg{S}*\({S}*test{S}*\){S}*\]{S}*(?:#\[[^\]]*\]{S}*)*(?:pub(?:{S}*\([^)]*\))?{S}+)?mod{S}+[A-Za-z_][A-Za-z0-9_]*{S}*;")
    });
    TESTS.replace_all(source, "\n")
}

/// The folder the declarations of `file` name their files in.
fn modules_dir(file: &str, roots: &HashSet<String>) -> String {
    let style = Style::native();
    let name = basename(style, file);
    if roots.contains(&norm(file)) || MOD_ROOTS.contains(&name.to_lowercase().as_str()) {
        return dirname(style, file);
    }
    join(style, &[&dirname(style, file), &module_name(file)])
}

/// Every file reached from `entries`, by `norm`ed path. `target` is not read, so it counts before it exists. `present`
/// takes a normed path; None when `declared` answers None for a file of the chain.
pub fn walk(
    entries: &[String],
    target: &str,
    present: impl Fn(&str) -> bool,
    mut declared: impl FnMut(&str) -> Option<Arc<Declared>>,
) -> Option<HashSet<String>> {
    let style = Style::native();
    let target = norm(target);
    // The files whose modules sit beside them: the entries, and every file a path attribute loads.
    let mut roots: HashSet<String> = entries.iter().map(|f| norm(f)).collect();
    let is_there = |key: &str| key == target || present(key);
    let mut seen = HashSet::new();
    let mut queue: Vec<String> = entries.to_vec();
    while let Some(file) = queue.pop() {
        let key = norm(&file);
        if !is_there(&key) || !seen.insert(key.clone()) || key == target {
            continue;
        }
        let dir = modules_dir(&file, &roots);
        let found = declared(&file)?;
        for name in &found.names {
            let beside = [join(style, &[&dir, &format!("{name}.rs")]), join(style, &[&dir, name, "mod.rs"])];
            queue.extend(beside.into_iter().find(|c| is_there(&norm(c))));
        }
        for placed in &found.placed {
            let loaded = resolve(style, &dirname(style, &file), &[placed]);
            roots.insert(norm(&loaded));
            queue.push(loaded);
        }
    }
    Some(seen)
}
