//! What one Rust file reaches by path (scripts/code-graph-rust-extract.mjs), read from its whole text, so a `use` over
//! several lines is one statement. A path inside an inline `mod name { … }` is told as the file's own module sees it.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use kit_store::js::regex;
use regex::Regex;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    let parts = [
        r#"#\[\s*path\s*=\s*"(?P<attr>[^"]*)"\s*\]"#,
        r"\b(?P<pub>pub(?:\s*\([^)]*\))?\s+)?use\s+(?P<use>[^;]+);",
        r"\b(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(?P<mod>[A-Za-z_]\w*)\s*(?P<end>[;{])",
        r"(?P<path>(?:crate|super|self|[a-z_][a-z0-9_]*)(?:::[A-Za-z_]\w*)+)",
        r"(?P<brace>[{}])",
    ];
    regex(&parts.join("|"))
});
static RAW: LazyLock<Regex> = LazyLock::new(|| regex(r##"^r(#*)""##));
static CHARACTER: LazyLock<Regex> = LazyLock::new(|| regex(r"^'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|[^\n])|[^'\\\n])'"));
static ALIASED: LazyLock<Regex> = LazyLock::new(|| regex(r"^(.*?)(?:\s+as\s+(\w+))?$"));

/// A name a `pub use` gives on, `*` for all of a module.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reexport {
    pub name: String,
    pub spec: String,
}

#[derive(Debug, Default)]
pub struct RustPaths {
    /// The paths of `use`, each to its end, and `mod x` or `mod x @file.rs` for a module in a file of its own.
    pub imports: Vec<String>,
    /// The paths the code names.
    pub paths: Vec<String>,
    pub reexports: Vec<Reexport>,
}

fn blank(out: &mut [u8], from: usize, to: usize) {
    let to = to.min(out.len());
    if from < to {
        out[from..to].iter_mut().filter(|byte| **byte != b'\n').for_each(|byte| *byte = b' ');
    }
}

fn find(text: &[u8], from: usize, wanted: &[u8]) -> Option<usize> {
    text.get(from..)?.windows(wanted.len()).position(|part| part == wanted).map(|at| from + at)
}

/// The end of the block comment at `from`; one may hold another.
fn comment_end(bytes: &[u8], from: usize) -> usize {
    let (mut at, mut depth) = (from, 0);
    loop {
        match (bytes[at], bytes.get(at + 1)) {
            (b'/', Some(b'*')) => (at, depth) = (at + 2, depth + 1),
            (b'*', Some(b'/')) => (at, depth) = (at + 2, depth - 1),
            _ => at += 1,
        }
        if at >= bytes.len() || depth == 0 {
            return at;
        }
    }
}

fn string_end(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at < bytes.len() && bytes[at] != b'"' {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    at
}

/// The text with its comments and the insides of its strings and characters made blank, every offset and line kept.
fn code_only(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut at = 0;
    while at < bytes.len() {
        let (byte, next) = (bytes[at], bytes.get(at + 1).copied().unwrap_or_default());
        let after_word = at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        at = match byte {
            b'/' if next == b'/' => {
                let end = find(bytes, at, b"\n").unwrap_or(bytes.len());
                blank(&mut out, at, end);
                end
            }
            b'/' if next == b'*' => {
                let end = comment_end(bytes, at);
                blank(&mut out, at, end);
                end
            }
            b'r' if matches!(next, b'"' | b'#') && !after_word => match RAW.captures(&text[at..]) {
                Some(open) => {
                    let (from, close) = (at + open[0].len(), format!("\"{}", &open[1]));
                    let end = find(bytes, from, close.as_bytes());
                    blank(&mut out, from, end.unwrap_or(bytes.len()));
                    end.map_or(bytes.len(), |end| end + close.len())
                }
                None => at + 1,
            },
            b'"' => {
                let end = string_end(bytes, at + 1);
                blank(&mut out, at + 1, end);
                end + 1
            }
            b'\'' => match CHARACTER.find(&text[at..]) {
                Some(found) => {
                    blank(&mut out, at + 1, at + found.len() - 1);
                    at + found.len()
                }
                None => at + 1,
            },
            _ => at + 1,
        };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn joined(a: &str, b: &str) -> String {
    if a.is_empty() || b.is_empty() { format!("{a}{b}") } else { format!("{a}::{b}") }
}

/// The parts between the commas that stand in no braces.
fn parts(text: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut from) = (Vec::new(), 0, 0);
    for (at, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
}

/// The paths of one `use`, with the name each goes by when it is given another.
fn leaves(body: &str, prefix: &str) -> Vec<(String, Option<String>)> {
    let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if body.is_empty() {
        return Vec::new();
    }
    let bare = |text: &str| text.split_whitespace().collect::<String>();
    if let Some(open) = body.find('{') {
        let head = bare(&body[..open]);
        let prefix = joined(prefix, head.strip_suffix("::").unwrap_or(&head));
        let close = body.rfind('}').filter(|close| *close > open).unwrap_or(body.len());
        return parts(&body[open + 1..close]).into_iter().flat_map(|part| leaves(part, &prefix)).collect();
    }
    let Some(found) = ALIASED.captures(&body) else { return Vec::new() };
    let leaf = bare(&found[1]);
    let leaf = if leaf == "self" { "" } else { &leaf };
    vec![(joined(prefix, leaf), found.get(2).map(|alias| alias.as_str().to_string()))]
}

/// A path written `depth` inline modules down, as the file's own module writes it. `None` when it stays in the file.
fn to_file_level(path: &str, depth: usize) -> Option<String> {
    if depth == 0 || path.starts_with("::") || path.starts_with("crate::") || path == "crate" {
        return Some(path.to_string());
    }
    let segments: Vec<&str> = path.split("::").collect();
    let ups = segments.iter().take_while(|segment| **segment == "super").count();
    match ups {
        0 if segments[0] == "self" => None,
        // Inside an inline module a bare first name can only be a crate.
        0 => Some(format!("::{path}")),
        _ if ups < depth => None,
        _ => {
            let start = if ups == depth { vec!["self"] } else { vec!["super"; ups - depth] };
            Some(start.into_iter().chain(segments[ups..].iter().copied()).collect::<Vec<_>>().join("::"))
        }
    }
}

pub fn rust_paths(text: &str) -> RustPaths {
    let code = code_only(text);
    let (mut imports, mut paths, mut reexports) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    // The brace depth at which each inline module around the current place began.
    let mut inline: Vec<i32> = Vec::new();
    let (mut braces, mut file_of_next, mut at) = (0, None::<String>, 0);
    while let Some(found) = TOKEN.captures_at(&code, at) {
        let whole = found.get(0).expect("a match has a whole");
        at = whole.end();
        let depth = inline.len();
        if let Some(attr) = found.name("attr") {
            file_of_next = Some(text.get(attr.range()).unwrap_or_default().to_string());
            continue;
        }
        if let Some(body) = found.name("use") {
            for (path, alias) in leaves(body.as_str(), "") {
                let Some(spec) = to_file_level(&path, depth) else { continue };
                let leaf = spec.rsplit("::").next().unwrap_or_default().to_string();
                let target = if leaf == "*" { spec.strip_suffix("::*").unwrap_or(&spec).to_string() } else { spec };
                if found.name("pub").is_some() {
                    let name = if leaf == "*" { leaf } else { alias.unwrap_or(leaf) };
                    reexports.push(Reexport { name, spec: target.clone() });
                }
                imports.insert(target);
            }
        } else if let Some(name) = found.name("mod") {
            if &found["end"] == "{" {
                inline.push(braces);
                braces += 1;
            } else if depth == 0 {
                let file = file_of_next.take().map(|file| format!(" @{file}")).unwrap_or_default();
                imports.insert(format!("mod {}{file}", name.as_str()));
            }
        } else if let Some(path) = found.name("path") {
            let before = path.start().checked_sub(1).map_or(b' ', |before| code.as_bytes()[before]);
            if before.is_ascii_alphanumeric() || matches!(before, b'_' | b':' | b'$') {
                // The rest of a longer name; a path may still begin further on.
                at = path.start() + 1;
                continue;
            }
            paths.extend(to_file_level(path.as_str(), depth));
        } else if whole.as_str() == "{" {
            braces += 1;
        } else {
            braces -= 1;
            if inline.last() == Some(&braces) {
                inline.pop();
            }
        }
        file_of_next = None;
    }
    RustPaths { imports: imports.into_iter().collect(), paths: paths.into_iter().collect(), reexports }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_use_is_told_to_each_of_its_ends() {
        let told = rust_paths("use a::{b, c::{d as e, self}};\npub use crate::x::*;\n#[path = \"odd.rs\"] mod odd;\nmod y;\n// use no::never;\nfn f() { let s = \"use s::t;\"; q::run(); Q::z(); }");
        assert_eq!(told.imports, ["a::b", "a::c", "a::c::d", "crate::x", "mod odd @odd.rs", "mod y"]);
        assert_eq!(told.paths, ["q::run"]);
        assert_eq!(told.reexports, [Reexport { name: "*".into(), spec: "crate::x".into() }]);
    }

    #[test]
    fn a_path_in_an_inline_module_is_told_from_the_file() {
        let told = rust_paths("mod tests { use super::a; use super::super::b; use c::d; fn f() { self::g(); 'x: loop {} let _ = '{'; } }\nuse e::f;");
        assert_eq!(told.imports, ["::c::d", "e::f", "self::a", "super::b"]);
        assert!(told.paths.is_empty());
    }

    #[test]
    fn text_that_never_ends_is_read_to_its_end() {
        for text in ["\"open\\", "/* open", "r#\"open", "'", "r#", "é'é'\"é\\é"] {
            assert_eq!(code_only(text).len(), text.len(), "{text}");
        }
    }
}
