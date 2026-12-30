//! Definitions and calls read with a parser (scripts/treesitter.mjs): JavaScript, TypeScript, Python, Rust and Go.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use kit_store::tickets::js_text::locale_compare;
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

use crate::extract::Symbol;

/// A capture under this name is a definition; what follows is its kind. The others are calls.
const DEFINITION: &str = "def.";

const JS_COMMON: &str = "
    (function_declaration name: (identifier) @def.function)
    (method_definition name: (property_identifier) @def.method)
    (call_expression function: (identifier) @ref)
    (call_expression function: (member_expression property: (property_identifier) @ref))";
const JS: &str = "
    (class_declaration name: (identifier) @def.class)";
const TS: &str = "
    (class_declaration name: (type_identifier) @def.class)
    (interface_declaration name: (type_identifier) @def.type)
    (type_alias_declaration name: (type_identifier) @def.type)
    (enum_declaration name: (identifier) @def.type)";
const PYTHON: &str = "
    (function_definition name: (identifier) @def.function)
    (class_definition name: (identifier) @def.class)
    (call function: (identifier) @ref)
    (call function: (attribute attribute: (identifier) @ref))";
const RUST: &str = "
    (function_item name: (identifier) @def.function)
    (struct_item name: (type_identifier) @def.type)
    (enum_item name: (type_identifier) @def.type)
    (trait_item name: (type_identifier) @def.type)
    (call_expression function: (identifier) @ref)
    (macro_invocation macro: (identifier) @ref)";
const GO: &str = "
    (function_declaration name: (identifier) @def.function)
    (method_declaration name: (field_identifier) @def.method)
    (type_declaration (type_spec name: (type_identifier) @def.type))
    (call_expression function: (identifier) @ref)";

struct Grammar {
    extensions: &'static [&'static str],
    language: Language,
    query: Query,
}

fn grammar(extensions: &'static [&'static str], language: Language, patterns: &[&str]) -> Grammar {
    let query = Query::new(&language, &patterns.concat()).expect("the patterns of this file name nodes of the grammar");
    Grammar { extensions, language, query }
}

static GRAMMARS: LazyLock<Vec<Grammar>> = LazyLock::new(|| {
    vec![
        grammar(&[".js", ".jsx", ".mjs", ".cjs"], tree_sitter_javascript::LANGUAGE.into(), &[JS_COMMON, JS]),
        grammar(&[".ts"], tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), &[JS_COMMON, TS]),
        grammar(&[".tsx"], tree_sitter_typescript::LANGUAGE_TSX.into(), &[JS_COMMON, TS]),
        grammar(&[".py"], tree_sitter_python::LANGUAGE.into(), &[PYTHON]),
        grammar(&[".rs"], tree_sitter_rust::LANGUAGE.into(), &[RUST]),
        grammar(&[".go"], tree_sitter_go::LANGUAGE.into(), &[GO]),
    ]
});

pub struct Precise {
    /// By line, then by name.
    pub symbols: Vec<Symbol>,
    /// The names called, each once, in order.
    pub refs: Vec<String>,
}

/// What a file with this extension defines and calls; `None` for a language without a grammar here.
pub fn read(extension: &str, text: &str) -> Option<Precise> {
    let grammar = GRAMMARS.iter().find(|grammar| grammar.extensions.contains(&extension))?;
    let mut parser = Parser::new();
    parser.set_language(&grammar.language).ok()?;
    let tree = parser.parse(text, None)?;
    let names = grammar.query.capture_names();
    let (mut symbols, mut refs) = (Vec::new(), BTreeSet::new());
    let mut cursor = QueryCursor::new();
    let mut captures = cursor.captures(&grammar.query, tree.root_node(), text.as_bytes());
    while let Some((found, at)) = captures.next() {
        let capture = found.captures[*at];
        let name = text.get(capture.node.byte_range()).unwrap_or_default().to_string();
        match names[capture.index as usize].strip_prefix(DEFINITION) {
            Some(kind) => symbols.push(Symbol { name, kind: kind.to_string(), line: capture.node.start_position().row + 1 }),
            None => {
                refs.insert(name);
            }
        }
    }
    symbols.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| locale_compare(&a.name, &b.name)));
    Some(Precise { symbols, refs: refs.into_iter().collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grammar_reads_its_language() {
        let names = |extension: &str, text: &str| {
            let read = read(extension, text).unwrap();
            (read.symbols.iter().map(|symbol| format!("{} {} {}", symbol.line, symbol.kind, symbol.name)).collect::<Vec<_>>().join(","), read.refs.join(","))
        };
        let told = |symbols: &str, refs: &str| (symbols.to_string(), refs.to_string());
        assert_eq!(names(".mjs", "function a() { b(); c.d(); }\nclass E { f() {} }"), told("1 function a,2 class E,2 method f", "b,d"));
        assert_eq!(names(".ts", "interface A {}\ntype B = A;\nenum C { x }\nclass D {}"), told("1 type A,2 type B,3 type C,4 class D", ""));
        assert_eq!(names(".tsx", "function A() { return <b/>; }"), told("1 function A", ""));
        assert_eq!(names(".py", "def a():\n    b()\nclass C: pass"), told("1 function a,3 class C", "b"));
        assert_eq!(names(".rs", "fn a() { b(); c!(); }\nstruct D; enum E {} trait F {}"), told("1 function a,2 type D,2 type E,2 type F", "b,c"));
        assert_eq!(names(".go", "package p\nfunc a() { b() }\ntype C int"), told("2 function a,3 type C", "b"));
        assert!(read(".lua", "").is_none());
    }
}
