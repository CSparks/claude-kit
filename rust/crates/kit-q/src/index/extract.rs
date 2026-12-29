//! The symbols of a file, found by line patterns (scripts/code-index-extract.mjs). The index files are shared with the
//! JavaScript, so both have to find the same ones.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_store::js;
use regex::{Captures, Regex};

/// fn struct enum trait union type mod const static macro impl use class var section heading package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    /// Counted from one.
    pub line: usize,
    /// The path of a `use`, the trait of an `impl`, the version of a package.
    pub scope: String,
}

/// A line pattern whose last group is the name. Without a fixed kind the first group is the kind.
type Rule = (Regex, Option<&'static str>);

const VISIBILITY: &str = r"(?:pub(?:\([^)]*\))?\s+)?";

fn rules(patterns: &[(&str, Option<&'static str>)]) -> Vec<Rule> {
    patterns.iter().map(|(source, kind)| (js::regex(source), *kind)).collect()
}

static RUST: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    rules(&[
        (&format!(r#"^\s*{VISIBILITY}(?:default\s+)?(?:async\s+|const\s+|unsafe\s+|extern\s+"[^"]*"\s+)*fn\s+(\w+)"#), Some("fn")),
        (&format!(r"^\s*{VISIBILITY}(struct|enum|trait|union|type|mod)\s+(\w+)"), None),
        (&format!(r"^\s*{VISIBILITY}(const|static)\s+(?:mut\s+)?(\w+)\s*:"), Some("const")),
        (r"^\s*macro_rules!\s+(\w+)", Some("macro")),
    ])
});
static SHADER: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    rules(&[
        (r"^\s*fn\s+(\w+)", Some("fn")),
        (r"^\s*struct\s+(\w+)", Some("struct")),
        (r"^\s*(?:const|override|let)\s+(\w+)", Some("const")),
        (r"^\s*(?:@[^\n]*?\s)?var(?:<[^>]*>)?\s+(\w+)", Some("var")),
    ])
});
static SCRIPT: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    rules(&[
        (r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*(\w+)", Some("fn")),
        (r"^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?class\s+(\w+)", Some("class")),
        (r"^\s*(?:export\s+)?(?:const|let|var)\s+(\w+)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\(|function|[\w$]+\s*=>)", Some("fn")),
        (r"^\s*(?:export\s+)?(?:const|let|var)\s+(\w+)\b", Some("const")),
        (r"^\s*(?:export\s+)?(?:interface|type|enum)\s+(\w+)", Some("type")),
    ])
});
static PYTHON: LazyLock<Vec<Rule>> =
    LazyLock::new(|| rules(&[(r"^\s*(?:async\s+)?def\s+(\w+)", Some("fn")), (r"^\s*class\s+(\w+)", Some("class"))]));

static IMPL: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^\s*(?:unsafe\s+)?impl(?:<[^>]*>)?\s+(?:([\w:<>, &']+?)\s+for\s+)?([\w:]+)"));
static USE: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]+);"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| js::regex(&format!(r"^#{{1,6}}\s+({}+?)\s*#*$", js::DOT)));
static SECTION: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^\s*\[\[?([^\]]+)\]\]?\s*$"));
static LOCK_FIELD: LazyLock<Regex> = LazyLock::new(|| js::regex(r#"^(name|version) = "([^"]+)"$"#));

const LOCK_FILE: &str = "Cargo.lock";
const LOCK_PACKAGE: &str = "[[package]]";

fn last_group<'a>(found: &Captures<'a>) -> &'a str {
    found.get(found.len() - 1).map_or("", |group| group.as_str())
}

fn tail<'a>(text: &'a str, separator: &str) -> &'a str {
    text.rsplit(separator).next().unwrap_or(text)
}

/// Adds `(name, path)` for each name a `use` brings in.
fn use_leaves(prefix: &str, spec: &str, out: &mut Vec<(String, String)>) {
    let Some(brace) = spec.find('{') else {
        let spec = jstext::trim(spec);
        let leaf = tail(tail(spec, " as "), "::");
        if !matches!(leaf, "" | "*" | "self") {
            let path = spec.split(" as ").next().unwrap_or(spec);
            out.push((leaf.to_string(), format!("{prefix}{path}")));
        }
        return;
    };
    let head = format!("{prefix}{}", jstext::trim(&spec[..brace]));
    // An unclosed list ends before the last character.
    let end = spec.rfind('}').unwrap_or_else(|| spec.char_indices().next_back().map_or(0, |(at, _)| at));
    let inner = spec.get(brace + 1..end).unwrap_or_default();
    let mut depth = 0i32;
    let mut current = String::new();
    for c in inner.chars() {
        depth += i32::from(c == '{') - i32::from(c == '}');
        if c == ',' && depth == 0 {
            use_leaves(&head, &current, out);
            current.clear();
        } else {
            current.push(c);
        }
    }
    if !jstext::trim(&current).is_empty() {
        use_leaves(&head, &current, out);
    }
}

fn lock_packages(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut open: Option<(String, usize)> = None;
    for (at, line) in text.split('\n').enumerate() {
        if jstext::trim(line) == LOCK_PACKAGE {
            open = None;
        } else if let Some(found) = LOCK_FIELD.captures(line) {
            if &found[1] == "name" {
                open = Some((found[2].to_string(), at + 1));
            } else if let Some((name, line)) = open.take() {
                out.push(Symbol { name, kind: "package".to_string(), line, scope: found[2].to_string() });
            }
        }
    }
    out
}

/// The symbols of one line of Rust that brings names in or implements for a type.
fn rust_links(line: &str) -> Option<Vec<(String, &'static str, String)>> {
    if let Some(found) = IMPL.captures(line) {
        let scope = found.get(1).map_or("", |group| group.as_str());
        return Some(vec![(tail(&found[2], "::").to_string(), "impl", scope.to_string())]);
    }
    let found = USE.captures(line)?;
    let spec = crate::text::words(&found[1]).collect::<Vec<_>>().join(" ");
    let mut leaves = Vec::new();
    use_leaves("", &spec, &mut leaves);
    Some(leaves.into_iter().map(|(name, scope)| (name, "use", scope)).collect())
}

pub fn symbols(lang: &str, text: &str, path: &str) -> Vec<Symbol> {
    if tail(path, "/") == LOCK_FILE {
        return lock_packages(text);
    }
    let one = |pattern: &Regex, kind: &str| {
        let named = |(at, line): (usize, &str)| {
            let name = pattern.captures(line)?[1].to_string();
            Some(Symbol { name, kind: kind.to_string(), line: at + 1, scope: String::new() })
        };
        text.split('\n').enumerate().filter_map(named).collect()
    };
    let rules: &[Rule] = match lang {
        "md" => return one(&HEADING, "heading"),
        "toml" => return one(&SECTION, "section"),
        "rust" => &RUST,
        "wgsl" | "glsl" | "rhai" => &SHADER,
        "js/ts" => &SCRIPT,
        "py" => &PYTHON,
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (at, text) in text.split('\n').enumerate() {
        let line = at + 1;
        if let Some(links) = (lang == "rust").then(|| rust_links(text)).flatten() {
            out.extend(links.into_iter().map(|(name, kind, scope)| Symbol { name, kind: kind.to_string(), line, scope }));
            continue;
        }
        let hit = rules.iter().find_map(|(pattern, kind)| pattern.captures(text).map(|found| (found, *kind)));
        if let Some((found, kind)) = hit {
            let name = last_group(&found).to_string();
            out.push(Symbol { name, kind: kind.unwrap_or(&found[1]).to_string(), line, scope: String::new() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(lang: &str, text: &str, path: &str) -> Vec<String> {
        symbols(lang, text, path).into_iter().map(|s| format!("{}:{}:{}:{}", s.line, s.kind, s.name, s.scope)).collect()
    }

    #[test]
    fn rust_lines() {
        let text = "pub(crate) async fn go() {\nimpl<T> fmt::Display for a::Row {\nunsafe impl Row {\npub use a::{b as c, d::{self, E}, *};\nstatic mut X: u8 = 1;\npub union U {";
        assert_eq!(found("rust", text, ""), ["1:fn:go:", "2:impl:Row:fmt::Display", "3:impl:Row:", "4:use:c:a::b", "4:use:E:a::d::E", "5:const:X:", "6:union:U:"]);
    }

    #[test]
    fn other_languages() {
        assert_eq!(found("js/ts", "export const f = (a) => 1;\nconst n = 2;\nclass A {}", ""), ["1:fn:f:", "2:const:n:", "3:class:A:"]);
        assert_eq!(found("md", "# One #\ntext\n## Two\r", ""), ["1:heading:One:", "3:heading:Two:"]);
        assert_eq!(found("toml", "[[a.b]]\r\n x = 1", ""), ["1:section:a.b:"]);
        assert_eq!(found("wgsl", "@group(0) var<uniform> u: U;", ""), ["1:var:u:"]);
        assert_eq!(found("toml", "version = 3\n[[package]]\nname = \"a\"\nversion = \"1.0\"\n", "x/Cargo.lock"), ["3:package:a:1.0"]);
    }
}
