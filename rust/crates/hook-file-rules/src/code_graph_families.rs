//! The per-language extraction table of code-graph (scripts/code-graph-families.mjs): each family names its
//! extensions, `imports` patterns (group 1 is the module or path) and `defs` patterns (group 1 is the symbol, with its
//! kind). Every pattern is matched against one line.
//!
//! `resolves_imports` marks a family whose imports become edges to repo files. The others give definitions and external
//! import nodes only. [`RELATIVE_IMPORT_TARGETS`] are component files with no family that js reaches by relative import.

use std::sync::LazyLock;

use regex::Regex;

use crate::pattern::pattern;

pub const RELATIVE_IMPORT_TARGETS: &[&str] = &[".vue", ".svelte"];

pub struct Family {
    pub name: &'static str,
    pub exts: &'static [&'static str],
    pub resolves_imports: bool,
    pub imports: Vec<Regex>,
    /// Pattern and the kind of symbol it defines.
    pub defs: Vec<(Regex, &'static str)>,
}

fn family(
    name: &'static str,
    exts: &'static [&'static str],
    resolves_imports: bool,
    imports: &[&str],
    defs: &[(&str, &'static str)],
) -> Family {
    Family {
        name,
        exts,
        resolves_imports,
        imports: imports.iter().map(|source| pattern(source)).collect(),
        defs: defs.iter().map(|(source, kind)| (pattern(source), *kind)).collect(),
    }
}

static FAMILIES: LazyLock<Vec<Family>> = LazyLock::new(|| {
    vec![
        family(
            "js",
            &[".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx"],
            true,
            &[
                r#"^{S}*import(?-u:\b)[^'"]*['"]([^'"]+)['"]"#,
                r#"(?-u:\b)require\({S}*['"]([^'"]+)['"]{S}*\)"#,
                r#"^{S}*export(?-u:\b)[^'"]*(?-u:\b)from{S}+['"]([^'"]+)['"]"#,
            ],
            &[
                (r"^{S}*(?:export{S}+)?(?:default{S}+)?(?:async{S}+)?function{S}+([A-Za-z_$][A-Za-z0-9_$]*)", "function"),
                (r"^{S}*(?:export{S}+)?class{S}+([A-Za-z_$][A-Za-z0-9_$]*)", "class"),
                (r"^{S}*(?:export{S}+)?(?:abstract{S}+)?(?:interface|type|enum){S}+([A-Za-z_$][A-Za-z0-9_$]*)", "type"),
                (r"^{S}*export{S}+(?:const|let|var){S}+([A-Za-z_$][A-Za-z0-9_$]*)", "const"),
            ],
        ),
        family(
            "python",
            &[".py"],
            false,
            &[r"^{S}*import{S}+([A-Za-z0-9_.]+)", r"^{S}*from{S}+([A-Za-z0-9_.]+){S}+import(?-u:\b)"],
            &[(r"^{S}*def{S}+([A-Za-z_][A-Za-z0-9_]*)", "function"), (r"^{S}*class{S}+([A-Za-z_][A-Za-z0-9_]*)", "class")],
        ),
        family(
            "rust",
            &[".rs"],
            true,
            &[],
            &[
                (r"^{S}*(?:pub{S}+)?(?:async{S}+)?fn{S}+([A-Za-z_][A-Za-z0-9_]*)", "function"),
                (r"^{S}*(?:pub{S}+)?(?:struct|enum|trait|type){S}+([A-Za-z_][A-Za-z0-9_]*)", "type"),
            ],
        ),
        family(
            "go",
            &[".go"],
            false,
            &[r#"^{S}*import{S}+(?:[A-Za-z0-9_.]+{S}+)?["`]([^"`]+)["`]"#],
            &[
                (r"^{S}*func{S}+(?:\([^)]*\){S}*)?([A-Za-z_][A-Za-z0-9_]*)", "function"),
                (r"^{S}*type{S}+([A-Za-z_][A-Za-z0-9_]*)", "type"),
            ],
        ),
        family(
            "c-family",
            &[".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".java", ".cs"],
            false,
            &[r#"^{S}*#{S}*include{S}+[<"]([^>"]+)[>"]"#, r"^{S}*import{S}+([A-Za-z0-9_.]+);"],
            &[
                (r"^{S}*(?:public|private|protected|static|final|{S})*(?-u:\b)class{S}+([A-Za-z_][A-Za-z0-9_]*)", "class"),
                (r"^{S}*(?:struct|enum|interface){S}+([A-Za-z_][A-Za-z0-9_]*)", "type"),
            ],
        ),
    ]
});

/// The families in table order.
pub fn families() -> &'static [Family] {
    &FAMILIES
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(line: &str, name: &str) -> (Vec<String>, Vec<(String, &'static str)>) {
        let family = families().iter().find(|f| f.name == name).unwrap();
        let first = |re: &Regex| re.captures(line).map(|c| c[1].to_string());
        (
            family.imports.iter().filter_map(first).collect(),
            family.defs.iter().filter_map(|(re, kind)| first(re).map(|s| (s, *kind))).collect(),
        )
    }

    #[test]
    fn the_families_are_listed_in_table_order() {
        let names: Vec<_> = families().iter().map(|f| f.name).collect();
        assert_eq!(names.join(", "), "js, python, rust, go, c-family");
    }

    #[test]
    fn a_line_gives_what_the_javascript_patterns_give() {
        assert_eq!(named("import { a } from './x.mjs';", "js").0, ["./x.mjs"]);
        assert_eq!(named("\u{feff}export default async function $go() {", "js").1, [("$go".to_string(), "function")]);
        assert_eq!(named("from a.b import c", "python").0, ["a.b"]);
        assert_eq!(named("pub async fn run(x: u8)", "rust").1, [("run".to_string(), "function")]);
        assert_eq!(named("func (s *S) Do() {", "go").1, [("Do".to_string(), "function")]);
        assert_eq!(named("public static class Foo {", "c-family").1, [("Foo".to_string(), "class")]);
        assert_eq!(named("#include <a/b.h>", "c-family").0, ["a/b.h"]);
    }
}
