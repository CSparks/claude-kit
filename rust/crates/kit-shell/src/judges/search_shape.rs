//! What kind of search a tool call is (hooks/lib/search-shape.mjs). Each answer is the JavaScript's row, keys in its
//! order: `tool`, `kind` (`q`, `code-graph`, `grep`, `rg`, `find`, `Grep`, `Glob`), `verb`, `lang`, `target` (`store`, the
//! `.ai` work store, or `code`), `pattern`, `shape` (`identifier`, `definition`, `path-ish`, `phrase`, `regex`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::git_subcommand::git_command;
use crate::js;
use crate::shell_segments::{segments, shell_tokens, unquote_spans};

use super::{around, pattern};

const GREP_TOOLS: [&str; 6] = ["grep", "egrep", "fgrep", "rg", "ag", "ack"];
const PATTERN_MAX: usize = 120;

const LINE: &str = r"[^\n\r\u{2028}\u{2029}]";

static STORE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"(?i)\.ai[\\/]|[\\/]projects[\\/][^\\/{s}"']+[\\/](?:tickets|decisions|inbox|questions|notes)[\\/]"#,
        s = js::SPACE_CLASS
    ))
});
static Q_VERB: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"(?i)q\.mjs["']?[{s}]+(?:--[^{s}]+[{s}]+)*([a-z-]+)"#, s = js::SPACE_CLASS))
});
static Q_QUERY_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"(?i)^{LINE}*q\.mjs["']?[{s}]+(?:--[^{s}]+[{s}]+)*[a-z-]+[{s}]*"#, s = js::SPACE_CLASS))
});
static GRAPH_QUERY: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"--query[{}]+([a-z-]+)", js::SPACE_CLASS)));
static GLOB_LANG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"(?:--include|--glob|-g)[{s}]*[={s}]?["']?\*?\.?([A-Za-z0-9]+)["']?"#, s = js::SPACE_CLASS))
});
static TYPE_LANG: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?:-t|--type)[{s}]+([A-Za-z0-9]+)", s = js::SPACE_CLASS)));
static EXTENSION_LANG: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| around(&format!(r#"\.([A-Za-z0-9]{{1,5}})(?=["'{s}*]|$)"#, s = js::SPACE_CLASS)));
static VALUE_FLAG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:-[ABCmgtjd]|--(?:include|glob|type|max-count|context|exclude|regexp))$"));
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*$"));
static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"^(?:pub[{}]+)?(?:fn|struct|enum|trait|impl|type|const|static|mod|class|function|def)(?-u:\b)",
        js::SPACE_CLASS
    ))
});
static PATH_ISH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_./\\-]+$"));

fn ext_lang(ext: &str) -> Option<&'static str> {
    Some(match ext.to_lowercase().as_str() {
        "rs" => "rust",
        "wgsl" => "wgsl",
        "glsl" => "glsl",
        "toml" => "toml",
        "md" => "md",
        "py" => "py",
        "json" => "json",
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" => "js/ts",
        _ => return None,
    })
}

fn type_lang(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "rust" => "rust",
        "py" | "python" => "py",
        "js" | "ts" => "js/ts",
        "md" => "md",
        "toml" => "toml",
        "json" => "json",
        _ => return None,
    })
}

fn lang_of(text: &str) -> &'static str {
    let first = |re: &Regex, lang: fn(&str) -> Option<&'static str>| {
        re.captures_iter(text).find_map(|c| c.get(1).and_then(|m| lang(m.as_str())))
    };
    first(&GLOB_LANG, ext_lang)
        .or_else(|| first(&TYPE_LANG, type_lang))
        .or_else(|| {
            EXTENSION_LANG.captures_iter(text).map_while(Result::ok).find_map(|c| c.get(1).and_then(|m| ext_lang(m.as_str())))
        })
        .unwrap_or("")
}

pub fn shape_of(text: &str) -> &'static str {
    let p = js::trim(text);
    if p.is_empty() {
        "regex"
    } else if IDENTIFIER.is_match(p) {
        "identifier"
    } else if DEFINITION.is_match(p.strip_prefix(r"\b").unwrap_or(p)) {
        "definition"
    } else if PATH_ISH.is_match(p) && p.contains(['.', '/', '\\']) {
        "path-ish"
    } else if p.contains(['\\', '^', '$', '[', ']', '(', ')', '|', '+', '?', '{', '}']) {
        "regex"
    } else {
        "phrase"
    }
}

fn cut(text: &str) -> String {
    let units = js::units(text);
    js::string(js::slice(&units, 0, PATTERN_MAX))
}

fn row(fields: &[(&str, &str)]) -> Value {
    let map: Map<String, Value> = fields.iter().map(|(key, value)| (key.to_string(), Value::from(*value))).collect();
    Value::Object(map)
}

fn positionals(tokens: &[String], skip: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = skip;
    while i < tokens.len() {
        let t = &tokens[i];
        if !t.starts_with('-') {
            out.push(unquote_spans(t));
        } else if VALUE_FLAG.is_match(t) {
            i += 1;
        }
        i += 1;
    }
    out
}

/// The lower-cased name of a command word without its directory.
fn tool_name(word: &str) -> String {
    let line_end = word.find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(word.len());
    let (head, tail) = word.split_at(line_end);
    let name = head.rsplit(['\\', '/']).next().unwrap_or(head);
    format!("{name}{tail}").to_lowercase()
}

fn target_of(text: &str) -> &'static str {
    if STORE.is_match(text) { "store" } else { "code" }
}

fn from_segment(text: &str, piped: bool) -> Option<Value> {
    let mut tokens = shell_tokens(js::trim(text));
    let mut tool = tool_name(tokens.first()?);
    let mut skip = 1;
    if tool == "xargs" {
        tokens.remove(0);
        while tokens.first().is_some_and(|t| t.starts_with('-')) {
            tokens.remove(0);
        }
        tool = tool_name(tokens.first().map_or("", String::as_str));
    }
    if tool == "node" && text.contains("q.mjs") {
        let verb = Q_VERB.captures(text).and_then(|c| c.get(1)).map_or("", |m| m.as_str());
        let query = cut(&Q_QUERY_LEAD.replace(text, ""));
        return Some(row(&[
            ("tool", "Bash"), ("kind", "q"), ("verb", verb), ("lang", ""), ("target", "code"), ("pattern", ""),
            ("shape", ""), ("queryText", &query),
        ]));
    }
    if tool == "node" && text.contains("code-graph.mjs") {
        let verb = GRAPH_QUERY.captures(text).and_then(|c| c.get(1)).map_or("", |m| m.as_str());
        return Some(row(&[
            ("tool", "Bash"), ("kind", "code-graph"), ("verb", verb), ("lang", ""), ("target", "code"), ("pattern", ""),
            ("shape", ""),
        ]));
    }
    let git = (tool == "git").then(|| git_command(tokens.get(1..).unwrap_or(&[]))).filter(|g| g.sub == "grep");
    if let Some(git) = &git {
        skip = tokens.len().saturating_sub(git.args.len());
    }
    let (lang, target) = (lang_of(text), target_of(text));
    if GREP_TOOLS.contains(&tool.as_str()) || git.is_some() {
        let found = positionals(&tokens, skip);
        // Filtering another command's output searches no files.
        if piped && found.len() <= 1 {
            return None;
        }
        let searched = cut(found.first().map_or("", String::as_str));
        let kind = if tool == "rg" { "rg" } else { "grep" };
        return Some(row(&[
            ("tool", "Bash"), ("kind", kind), ("lang", lang), ("target", target), ("pattern", &searched),
            ("shape", shape_of(&searched)),
        ]));
    }
    matches!(tool.as_str(), "find" | "get-childitem" | "gci").then(|| {
        row(&[("tool", "Bash"), ("kind", "find"), ("lang", lang), ("target", target), ("pattern", ""), ("shape", "")])
    })
}

/// `String(value || '')`.
fn field(input: &Value, key: &str) -> String {
    match &input[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.as_f64() != Some(0.0) => n.to_string(),
        Value::Bool(true) => "true".to_string(),
        _ => String::new(),
    }
}

pub fn classify_calls(tool_name: &str, input: &Value) -> Vec<Value> {
    match tool_name {
        "Grep" => {
            let searched = cut(&field(input, "pattern"));
            let lang = type_lang(&field(input, "type"))
                .unwrap_or_else(|| lang_of(&format!("{} {}", field(input, "glob"), field(input, "path"))));
            vec![row(&[
                ("tool", "Grep"), ("kind", "Grep"), ("lang", lang), ("target", target_of(&field(input, "path"))),
                ("pattern", &searched), ("shape", shape_of(&searched)),
            ])]
        }
        "Glob" => {
            let searched = field(input, "pattern");
            vec![row(&[
                ("tool", "Glob"), ("kind", "Glob"), ("lang", lang_of(&searched)),
                ("target", target_of(&field(input, "path"))), ("pattern", &cut(&searched)), ("shape", ""),
            ])]
        }
        "Bash" | "PowerShell" => segments(&field(input, "command"), "")
            .parts
            .iter()
            .filter_map(|s| from_segment(&s.text, s.after == "|"))
            .collect(),
        _ => Vec::new(),
    }
}
