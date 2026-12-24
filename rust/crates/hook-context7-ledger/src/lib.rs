//! PostToolUse (`mcp__*context7*`): the usage ledger of the metered docs source (hooks/context7-ledger.mjs). One JSON line
//! per call goes to the ledger, in any repo, and a note names the kit's own document when one covers the library. The call
//! has already run, so nothing is ever refused.

use std::fs::{create_dir_all, read_to_string, OpenOptions};
use std::io::Write;
use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use regex::Regex;
use serde_json::{json, Map, Value};

pub const CHECK: &dyn Check = &Context7Ledger;

const LEDGER_ENV: &str = "CLAUDE_KIT_CONTEXT7_LEDGER";
const LIBRARY_KEYS: [&str; 4] = ["libraryName", "libraryId", "library", "context7CompatibleLibraryID"];
const QUERY_KEYS: [&str; 3] = ["query", "topic", "prompt"];
const EXTRACT_MAX: usize = 200;
const MIN_TOKEN: usize = 3;

static CONTEXT7_TOOL: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)^mcp__.*context7").expect("a fixed pattern"));
static LINKED_DOC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]\(([^)]+\.md)\)").expect("a fixed pattern"));
static BARE_DOC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9A-Za-z_.-]+\.md)").expect("a fixed pattern"));

pub struct Context7Ledger;

impl Check for Context7Ledger {
    fn name(&self) -> &'static str {
        "context7-ledger"
    }

    fn check_id(&self) -> &'static str {
        "ledger"
    }

    fn run(&self, call: &Call) -> Verdict {
        let tool = call.payload.tool_name();
        if !CONTEXT7_TOOL.is_match(tool) {
            return Ok(Answer::pass());
        }
        let query = extract_query(call.payload.tool_input());
        // An unwritable ledger never holds up the call.
        let _ = append_row(&ledger_path(call), &json!({ "ts": call.iso_now(), "tool": tool, "query": query }));
        Ok(match covering_doc(call, &query) {
            Some(file) => Answer::pass().note(&format!(
                "[context7-ledger] KB already covers this: research/{file} — read it before the next metered call (KIT-D055: kit KB first, context7 last). Distil this answer back into that doc.\n"
            )),
            None => Answer::pass(),
        })
    }
}

fn ledger_path(call: &Call) -> String {
    match call.env.non_empty(LEDGER_ENV) {
        Some(path) => path.to_string(),
        None => jspath::join(Style::native(), &[&call.env.home_dir(), ".claude", "context7-ledger.jsonl"]),
    }
}

fn append_row(path: &str, row: &Value) -> std::io::Result<()> {
    create_dir_all(jspath::dirname(Style::native(), path))?;
    OpenOptions::new().create(true).append(true).open(path)?.write_all(format!("{}\n", jstext::to_json(row)).as_bytes())
}

fn first_text<'a>(input: &'a Map<String, Value>, keys: &[&str]) -> &'a str {
    keys.iter().filter_map(|key| input.get(*key)?.as_str()).map(jstext::trim).find(|text| !text.is_empty()).unwrap_or("")
}

/// The library and the query the call paid for, as one short text.
pub fn extract_query(input: &Map<String, Value>) -> String {
    let parts: Vec<&str> = [first_text(input, &LIBRARY_KEYS), first_text(input, &QUERY_KEYS)].into_iter().filter(|part| !part.is_empty()).collect();
    let units: Vec<u16> = parts.join(" | ").encode_utf16().take(EXTRACT_MAX).collect();
    String::from_utf16_lossy(&units)
}

fn covering_doc(call: &Call, query: &str) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let index = [call.env.get("CLAUDE_PLUGIN_ROOT").unwrap_or(""), &call.kit_root]
        .into_iter()
        .filter(|root| !root.is_empty())
        .map(|root| jspath::join(Style::native(), &[root, "research", "README.md"]))
        .find(|path| std::path::Path::new(path).exists())?;
    let asked = query.to_lowercase();
    let docs = kb_docs(&read_to_string(index).ok()?);
    docs.into_iter().find(|doc| doc.tokens.iter().any(|token| asked.contains(token))).map(|doc| doc.file)
}

pub struct KbDoc {
    pub file: String,
    pub tokens: Vec<String>,
}

/// The documents of the index table: rows whose first cell links or names a `.md` file.
pub fn kb_docs(index_text: &str) -> Vec<KbDoc> {
    index_text.split('\n').filter(|line| jstext::trim(line).starts_with('|')).filter_map(kb_doc).collect()
}

fn kb_doc(line: &str) -> Option<KbDoc> {
    let cell = line.split('|').nth(1)?;
    let file = LINKED_DOC.captures(cell).or_else(|| BARE_DOC.captures(cell))?.get(1)?.as_str();
    let name = jspath::basename(Style::native(), file).strip_suffix(".md")?.to_lowercase();
    let name = name.strip_prefix("lib-").unwrap_or(&name);
    let tokens: Vec<String> = name.split(['-', '_', '.']).filter(|token| token.encode_utf16().count() >= MIN_TOKEN).map(str::to_string).collect();
    (!tokens.is_empty()).then(|| KbDoc { file: file.to_string(), tokens })
}
