//! Is a delegation read-only (hooks/dispatch-readonly.mjs): a built-in analytical type, a definition whose tools hold no
//! writer, or a dispatcher's declaration. Unknown types and all-tools definitions are writers.

use kit_base::jstext;
use serde_json::Value;

use crate::tickets::gate_tokens::READ_ONLY;
use crate::tickets::model_tag::Definitions;

const WRITE_TOOLS: [&str; 4] = ["edit", "write", "notebookedit", "multiedit"];
const BUILTIN_READ_ONLY: [&str; 4] = ["explore", "plan", "claude-code-guide", "patch-worker"];
const PATCH_WORKER: &str = "patch-worker";

fn short_name(kind: &str) -> String {
    jstext::trim(kind.rsplit(':').next().unwrap_or("")).to_lowercase()
}

/// The reason a dispatcher gave for treating a writer-capable type as read-only, or empty.
pub fn declared_read_only(prompt: &str) -> String {
    let found = READ_ONLY.regex().and_then(|pattern| pattern.captures(prompt));
    found.and_then(|c| c.get(1)).map_or_else(String::new, |reason| jstext::trim(reason.as_str()).to_string())
}

pub fn read_only_type(definitions: &Definitions, root: &str, kind: &str) -> bool {
    if BUILTIN_READ_ONLY.contains(&short_name(kind).as_str()) {
        return true;
    }
    let tools = definitions.definition_tools(root, kind);
    // A scoped grant such as `Write(docs/**)` is still a writer.
    let writes = |tool: &String| WRITE_TOOLS.iter().any(|w| jstext::trim(tool.split('(').next().unwrap_or("")).eq_ignore_ascii_case(w));
    tools.is_some_and(|tools| !tools.iter().any(writes))
}

pub fn read_only_dispatch(definitions: &Definitions, root: &str, kind: &str, prompt: &str) -> bool {
    !declared_read_only(prompt).is_empty() || read_only_type(definitions, root, kind)
}

fn declared_on(row: &Value) -> bool {
    match row.get("readOnly") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn scope(row: &Value) -> &str {
    row.get("scope").and_then(Value::as_str).unwrap_or("")
}

/// A roster row is read-only by its recorded declaration or by its scope's definition.
pub fn read_only_row(definitions: &Definitions, root: &str, row: &Value) -> bool {
    declared_on(row) || read_only_type(definitions, root, scope(row))
}

/// Does the row's agent carry ticket work that can be left open? A patch-worker owns its ticket through the broker.
pub fn owns_work(definitions: &Definitions, root: &str, row: &Value) -> bool {
    !declared_on(row) && (short_name(scope(row)) == PATCH_WORKER || !read_only_type(definitions, root, scope(row)))
}
