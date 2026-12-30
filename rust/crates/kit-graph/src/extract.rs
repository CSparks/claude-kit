//! What one file imports, defines and calls. A language without a parser here is read line by line with patterns
//! (scripts/code-graph.mjs).

use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

use hook_file_rules::code_graph_families::{families, Family};
use kit_store::js::regex;
use regex::Regex;
use serde_json::{json, Value};

use crate::precise;
use crate::rust_paths::{rust_paths, Reexport};

/// Extensions read by the general patterns alone.
const OTHER_EXTENSIONS: [&str; 11] = [".kt", ".swift", ".rb", ".php", ".scala", ".sh", ".lua", ".dart", ".vue", ".svelte", ".zig"];
pub const RUST: &str = "rust";

/// Shapes many languages share.
static ANY_IMPORT: LazyLock<Regex> = LazyLock::new(|| regex(r#"\b(?:import|include|require|use|using)\b[^'"`<]*['"`<]([^'"`>]+)['">`]"#));
static ANY_DEFINITION: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    vec![
        (regex(r"^\s*(?:export\s+|pub\s+|public\s+)?(?:func|fn|def|function|sub|proc)\s+([A-Za-z_]\w*)"), "function"),
        (regex(r"^\s*(?:export\s+|pub\s+|public\s+)?(?:class|struct|interface|trait|type|enum)\s+([A-Za-z_]\w*)"), "type"),
    ]
});

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    /// The first line is 1.
    pub line: usize,
}

impl Symbol {
    pub fn json(&self) -> Value {
        json!({ "name": self.name, "kind": self.kind, "line": self.line })
    }
}

/// One file of the graph.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct File {
    /// Relative to the graph's root, with `/`.
    pub path: String,
    pub lang: String,
    pub imports: Vec<String>,
    pub symbols: Vec<Symbol>,
    pub refs: Vec<String>,
    /// Read with a parser.
    pub precise: bool,
    /// Of a Rust file: the paths its code names, and what it exports again.
    pub rust: Option<(Vec<String>, Vec<Reexport>)>,
}

impl File {
    pub fn defines(&self, name: &str) -> bool {
        self.symbols.iter().any(|symbol| symbol.name == name)
    }

    pub fn json(&self) -> Value {
        let symbols: Vec<Value> = self.symbols.iter().map(Symbol::json).collect();
        let mut file = json!({ "path": self.path, "lang": self.lang, "imports": self.imports, "symbols": symbols, "refs": self.refs, "precise": self.precise });
        if let (Some(cells), Some((paths, reexports))) = (file.as_object_mut(), &self.rust) {
            cells.insert("paths".to_string(), json!(paths));
            cells.insert("reexports".to_string(), reexports.iter().map(|one| json!({ "name": one.name, "spec": one.spec })).collect());
        }
        file
    }
}

/// The extension of a path with its dot, "" for a name that has none or starts with its only dot.
pub fn extension(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or_default();
    name.rfind('.').filter(|at| *at > 0).map_or("", |at| &name[at..])
}

pub fn family_of(extension: &str) -> Option<&'static Family> {
    families().iter().find(|family| family.exts.contains(&extension))
}

/// Every extension the graph reads, in the order an import without one is tried.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    families().iter().flat_map(|family| family.exts.iter().copied()).chain(OTHER_EXTENSIONS)
}

fn defined(lines: &[&str], family: Option<&Family>) -> Vec<Symbol> {
    let own = family.map_or(&[][..], |family| &family.defs);
    let mut symbols = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let mut seen = HashSet::new();
        for (rule, kind) in own.iter().chain(ANY_DEFINITION.iter()) {
            let Some(name) = rule.captures(line).and_then(|found| found.get(1)) else { continue };
            if seen.insert(name.as_str()) {
                symbols.push(Symbol { name: name.as_str().to_string(), kind: (*kind).to_string(), line: at + 1 });
            }
        }
    }
    symbols
}

fn imported(lines: &[&str], family: Option<&Family>) -> Vec<String> {
    let rules: Vec<&Regex> = family.into_iter().flat_map(|family| &family.imports).chain([&*ANY_IMPORT]).collect();
    let mut names = BTreeSet::new();
    for line in lines {
        names.extend(rules.iter().filter_map(|rule| rule.captures(line)?.get(1).map(|name| name.as_str().to_string())));
    }
    names.into_iter().collect()
}

/// Reads the text of the file at `path`.
pub fn read(path: &str, text: &str) -> File {
    let extension = extension(path);
    let family = family_of(extension);
    let lang = family.map_or_else(|| extension.replacen('.', "", 1), |family| family.name.to_string());
    let lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let (imports, rust) = if lang == RUST {
        let told = rust_paths(text);
        (told.imports, Some((told.paths, told.reexports)))
    } else {
        (imported(&lines, family), None)
    };
    let parsed = precise::read(extension, text);
    let precise = parsed.is_some();
    let (symbols, refs) = parsed.map_or_else(|| (defined(&lines, family), Vec::new()), |parsed| (parsed.symbols, parsed.refs));
    File { path: path.to_string(), lang, imports, symbols, refs, precise, rust }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_without_a_parser_is_read_by_its_lines() {
        let file = read("a/b.rb", "require \"json\"\ndef run\nend\n");
        assert_eq!((file.lang.as_str(), file.imports.join(","), file.precise), ("rb", "json".to_string(), false));
        assert_eq!(file.symbols, [Symbol { name: "run".into(), kind: "function".into(), line: 2 }]);
        assert_eq!([extension("a.d.ts"), extension(".env"), extension("x/Makefile")], [".ts", "", ""]);
    }

    #[test]
    fn a_script_names_what_it_imports_and_calls() {
        let file = read("a.mjs", "import { x } from './x.mjs';\r\nexport function go() { x(); }\n");
        assert_eq!((file.imports.join(","), file.refs.join(","), file.defines("go"), file.precise), ("./x.mjs".into(), "x".into(), true, true));
    }
}
