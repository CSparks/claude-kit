//! The command line of `code-graph`.

use std::fs;
use std::sync::LazyLock;

use hook_file_rules::code_graph_families::RELATIVE_IMPORT_TARGETS;
use kit_base::local_path::LocalPath;
use kit_base::whole_write;
use kit_q::ctx::Ctx;
use kit_store::command::{file_error, Answer, Call, FAILED, MISUSED};
use kit_store::js::regex;
use regex::Regex;
use serde_json::{json, Value};

use crate::codemap;
use crate::extract::{extension, family_of};
use crate::graph::Graph;

const USAGE: &str = "usage: code-graph [root|status] [--out <graph.json>] [--query <q> [arg]] [--codemap-check <file>]
  status                             index health: file/edge counts, mode, stale entries
  --query importers-of <path>        modules that import <path>
  --query defines <symbol>           files defining <symbol>
  --query references-of <symbol>     files referencing <symbol>
  --query surface <path>             a module's exported surface
  --query duplicate-defines <symbol> twins of <symbol> — flags the superseded one
  --query entry-points               app roots (more than one = more than one app)
  (no --query)                       build the graph and print it as JSON; --out writes it
  --legacy                           include the repo's frozen legacy_dir (left out by default)
";
/// A path that names one file, for it has an extension.
static NAMES_A_FILE: LazyLock<Regex> = LazyLock::new(|| regex(r"\.[A-Za-z0-9]{1,6}$"));

#[derive(Default)]
struct Asked {
    root: Option<String>,
    out: Option<String>,
    query: Option<String>,
    about: Option<String>,
    codemap: Option<String>,
    status: bool,
    legacy: bool,
}

fn asked(args: &[String]) -> Asked {
    let mut asked = Asked::default();
    let mut args = args.iter().cloned();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => asked.out = args.next(),
            "--query" => (asked.query, asked.about) = (args.next(), args.next()),
            "--legacy" => asked.legacy = true,
            "--codemap-check" => asked.codemap = args.next(),
            "status" => asked.status = true,
            _ if arg.starts_with("--") => {}
            _ => asked.root = Some(arg),
        }
    }
    let given = |value: Option<String>| value.filter(|value| !value.is_empty());
    Asked { out: given(asked.out), query: given(asked.query), codemap: given(asked.codemap), ..asked }
}

fn refused(code: i32, stderr: String) -> Answer {
    Answer { stderr, code, ..Answer::default() }
}

fn printed(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

/// The warning for files the graph could not read, "" for none.
fn stale_notice(graph: &Graph) -> String {
    if graph.stale.is_empty() {
        return String::new();
    }
    let gone: Vec<String> = graph.stale.iter().map(|file| format!("{} ({})", file.path, file.reason)).collect();
    format!(
        "code-graph: index is STALE — {} file(s) in the source list could not be read (deleted/renamed but still listed):\n  {}\nResults below EXCLUDE them. Rebuild: git add -A (or git status) in {}, then re-run.\n",
        gone.len(),
        gone.join("\n  "),
        graph.place()
    )
}

fn told(graph: &Graph, stdout: String) -> Answer {
    let stderr = stale_notice(graph);
    Answer { stdout, code: if stderr.is_empty() { 0 } else { FAILED }, stderr }
}

/// Why an empty answer does not mean that there is nothing.
fn not_covered(graph: &Graph, query: &str, about: &str, is_empty: bool) -> Option<String> {
    let count = graph.files.len();
    if count == 0 {
        return Some(format!(
            "code-graph: NOT-INDEXED — 0 source files indexed at {}. The graph is empty (no JS/TS or known-source files here, or an unbuilt/foreign repo), so '{query}' cannot be answered — this is NOT \"no match\". Use grep for discovery (a --include=*.<ext> grep is allowed by the query-gate for non-JS/TS source).",
            graph.place()
        ));
    }
    if !["surface", "importers-of"].contains(&query) || !NAMES_A_FILE.is_match(about) {
        return None;
    }
    let Some(file) = graph.file(about) else {
        return Some(format!(
            "code-graph: PATH-NOT-INDEXED — '{about}' is not in the graph ({count} files indexed). Check the path or spelling; the file's language may be un-indexed. An empty result here means \"unknown path\", not \"no surface\"."
        ));
    };
    let extension = extension(about);
    let is_resolved = family_of(extension).is_some_and(|family| family.resolves_imports) || RELATIVE_IMPORT_TARGETS.contains(&extension);
    (query == "importers-of" && !is_resolved && is_empty).then(|| {
        format!(
            "code-graph: IMPORTS-NOT-RESOLVED — '{about}' is indexed, but code-graph does not resolve {} imports to files, so [] here is NOT \"no importers\". Search for the module's name with q code instead.",
            file.lang
        )
    })
}

fn queried(graph: &Graph, query: &str, about: &str) -> Answer {
    let result = match query {
        "importers-of" => graph.importers_of(about),
        "defines" => graph.defines(about),
        "references-of" => graph.references_of(about),
        "surface" => graph.surface(about),
        "duplicate-defines" => graph.duplicate_defines(about),
        "entry-points" => return told(graph, printed(&graph.entry_points())),
        _ => {
            let known = "importers-of | defines | references-of | surface | duplicate-defines | entry-points";
            return refused(MISUSED, format!("unknown query '{query}' ({known})\n"));
        }
    };
    let is_empty = result.as_array().is_some_and(Vec::is_empty);
    match not_covered(graph, query, about, is_empty) {
        Some(why) => Answer { stdout: printed(&result), stderr: format!("{why}\n"), code: FAILED },
        None => told(graph, printed(&result)),
    }
}

fn checked(graph: &Graph, name: &str, map: &str) -> Answer {
    let paths: Vec<&str> = graph.files.iter().map(|file| file.path.as_str()).collect();
    let found = codemap::check(map, &paths);
    let part = |head: &str, paths: &[String]| if paths.is_empty() { String::new() } else { format!("{head}:\n  {}\n", paths.join("\n  ")) };
    let faults = part("UNDOCUMENTED (in code, not in CODEMAP)", &found.undocumented) + &part("STALE (in CODEMAP, not in code)", &found.stale);
    if faults.is_empty() {
        return Answer { stdout: format!("codemap-check: clean ({} files vs {name})\n", paths.len()), ..Answer::default() };
    }
    refused(FAILED, faults)
}

fn mode(graph: &Graph) -> &'static str {
    if graph.is_precise() { "precise (tree-sitter)" } else { "heuristic" }
}

fn status(graph: &Graph) -> String {
    let symbols: usize = graph.files.iter().map(|file| file.symbols.len()).sum();
    let stale: Vec<Value> = graph.stale.iter().map(|file| file.json()).collect();
    printed(&json!({
        "root": graph.place(), "files": graph.files.len(), "edges": graph.edges().len(), "symbols": symbols,
        "mode": mode(graph), "coverage": graph.coverage(), "stale": stale,
    }))
}

fn write(out: &LocalPath, text: &str) -> Result<(), String> {
    if !out.stays_local() {
        return Err(format!("'{out}' is not written: a link on its way leads off the local drives"));
    }
    if let Some(folder) = out.parent() {
        fs::create_dir_all(folder.as_str()).map_err(|why| file_error(&why, "mkdir", folder.as_str()))?;
    }
    whole_write::write(out.as_str(), text).map_err(|why| file_error(&why, "open", out.as_str()))
}

fn read(file: &LocalPath) -> Result<String, String> {
    file.read().map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|why| file_error(&why, "open", file.as_str()))
}

/// The answer, or why a path the command line names is not opened.
fn answer(call: &Call) -> Result<Answer, Answer> {
    let asked = asked(&call.args);
    let local = |path: &str| {
        let far = || refused(MISUSED, format!("code-graph: '{path}' is not on a local drive, and code-graph opens nothing else\n"));
        LocalPath::of(path, &call.cwd).ok_or_else(far)
    };
    let root = local(asked.root.as_deref().filter(|root| !root.is_empty()).unwrap_or("."))?;
    let out = asked.out.as_deref().map(local).transpose()?;
    let map = asked.codemap.as_deref().map(local).transpose()?;
    if !root.is_dir() {
        let root = asked.root.unwrap_or_else(|| root.to_string());
        return Err(refused(MISUSED, format!("code-graph: '{root}' is not a directory — a positional argument is the repo ROOT.\n{USAGE}\n")));
    }
    let graph = Graph::build(&Ctx::new(call.env.clone(), call.cwd.clone(), call.kit_root.clone()), &root, asked.legacy, call.now_ms);
    let failed = |why: String| refused(FAILED, format!("code-graph: {why}\n"));
    if asked.status {
        return Ok(told(&graph, status(&graph)));
    }
    if let (Some(map), Some(name)) = (map, &asked.codemap) {
        return read(&map).map(|map| checked(&graph, name, &map)).map_err(failed);
    }
    if let Some(query) = asked.query {
        return Ok(queried(&graph, &query, asked.about.as_deref().unwrap_or_default()));
    }
    let edges = graph.edges();
    let whole = printed(&graph.json(&edges));
    let (Some(file), Some(name)) = (out, &asked.out) else { return Ok(told(&graph, whole)) };
    write(&file, whole.trim_end()).map_err(failed)?;
    Ok(told(&graph, format!("code-graph: {} files, {} edges, {} -> {name}\n", graph.files.len(), edges.len(), mode(&graph))))
}

/// Answers one command line.
pub fn run(call: &Call) -> Option<Answer> {
    if call.args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Some(Answer { stdout: USAGE.to_string(), ..Answer::default() });
    }
    Some(answer(call).unwrap_or_else(|refusal| refusal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_base::Env;

    #[test]
    fn a_path_on_another_machine_is_never_opened() {
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        for far in ["//host", r"\\host", "//host/", r"\??\UNC\host\share", "//host/share/a"] {
            for words in [&[far][..], &[far, "status"], &["--out", far], &["--codemap-check", far]] {
                let args = words.iter().map(|word| (*word).to_string()).collect();
                let told = run(&Call::new(args, here.clone(), Env::from_pairs([("", ""); 0]), here.clone(), 0)).unwrap();
                assert!(told.code == MISUSED && told.stderr.contains("is not on a local drive"), "{words:?}: {told:?}");
            }
        }
    }
}
