//! "Every store write goes through a kit command", as a pure decision for the pre-write hook, check `store-write`
//! (hooks/lib/store-write-gate.mjs). Hand Writes and Edits are refused for: creating a file in a typed store folder,
//! changing an existing item there, and any write to `SESSION.md`, the generated views and the hook-owned logs.
//! Templates and READMEs are not items. Every refusal names the verb that makes the change.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::pattern::{lazy, slashed};
use crate::store_write_verb::{exact_verb, ExactVerb};

const PROSE: &str = "t notes <id> \"<prose>\" (append) | t edit <id> --section Description|Plan|Notes|Body --file <path> (replace)";
const INDEXER: &str = "node scripts/index-tickets.mjs";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub rel: String,
    pub command: String,
    pub why: String,
    /// For an Edit of an existing ticket, the one verb for the part it touches.
    pub exact: Option<ExactVerb>,
}

/// The verbs that change an existing item of a store folder.
pub fn item_verbs(folder: &str) -> Option<String> {
    Some(match folder {
        "tickets" => format!("t status <id> <state> | t tick | t criterion | t link / t unlink | t comment <id> \"<text>\" --author <who> | {PROSE}"),
        "decisions" => "t revise <id> [--status-to <s>] [--summary \"<text>\"] [--file <draft.md>] | t notes <id> \"<prose>\"".to_string(),
        "questions" => "t ask <id> | t resolve <id> \"<answer>\" | t notes <id> \"<prose>\"".to_string(),
        "notes" => PROSE.to_string(),
        "epics" | "requests" => format!("t status <id> <state> | {PROSE}"),
        "red-by-design" => "t red-by-design add <test> --decided-by <id,...> --reason \"<why>\" (renews) | t red-by-design remove <test>".to_string(),
        _ => return None,
    })
}

/// The command that creates an item of a store folder, and what the item is called.
fn create(folder: &str) -> Option<(&'static str, &'static str)> {
    Some(match folder {
        "tickets" => ("t new <type> \"<title>\" [--description \"<text>\" | --file <path>]", "a ticket"),
        "decisions" => ("t decide --file <draft.md>", "a decision"),
        "questions" => ("t question \"<question>\" [--answerable-by chris|claude]", "a question"),
        "notes" => ("t note \"<title>\" [--body \"<text>\" | --file <path>]", "a note"),
        "epics" => ("t epic \"<title>\" [--body \"<text>\" | --file <path>]", "an epic"),
        "requests" => ("t request \"<title>\" [--body \"<text>\" | --file <path>]", "a request"),
        "inbox" => ("cap [type] \"<text>\"  (then triage promotes it)", "an inbox capture"),
        "resolved" => ("cap --done [type] \"<text>\"", "a resolved event"),
        "reminders" => ("rem add \"<title>\" --every <days>", "a reminder"),
        "red-by-design" => ("t red-by-design add <test> --decided-by <id,...> --reason \"<why>\"", "a red-by-design entry"),
        _ => return None,
    })
}

/// The command and name of a file no hand writes.
fn fixed(rel: &str) -> Option<(&'static str, &'static str)> {
    Some(match rel {
        "SESSION.md" => ("t session \"<text>\" | --file <path> [--append] | --fix \"<old>\" \"<new>\" | --drop \"<text>\"", "the resume anchor"),
        "agents.jsonl" => ("(written by the Task hooks; no hand edit)", "the agent roster"),
        "agents-progress.jsonl" => ("(written by the progress hook; no hand edit)", "the agent progress log"),
        "uat-handoffs.jsonl" => ("t uat --run \"<what he runs>\" --do \"<what to do in it>\"", "the UAT handoff record"),
        "read-receipts.json" => ("t ack <id>#<n> --agent <name>", "the read receipts"),
        "model-lineup.json" => ("node scripts/model-refresh.mjs", "the model lineup"),
        "REGRESSIONS.md" | "SUPERSEDED.md" | "tickets/INDEX.md" => (INDEXER, "a generated view"),
        _ => return None,
    })
}

/// The store folder a slashed path sits in and the path below it: `<x>/.ai/` or a central `<x>/projects/<name>/`, only
/// where that folder carries `config.yml`.
fn split_store(norm: &str) -> Option<(&str, &str)> {
    let inside = norm.rfind("/.ai/").map(|i| (&norm[..i + 4], &norm[i + 5..]));
    let central = lazy!(r"^([^\n\r]*/projects/[^/]+)/([^\n\r]+)$")
        .captures(norm)
        .and_then(|c| Some((c.get(1)?.as_str(), c.get(2)?.as_str())));
    [inside, central].into_iter().flatten().find(|(base, _)| Path::new(&format!("{base}/config.yml")).exists())
}

fn roadmap_generated(base: &str) -> bool {
    fs::read(format!("{base}/config.yml"))
        .is_ok_and(|bytes| lazy!(r"(?m)^roadmap_mode:[ \t]*generated").is_match(&String::from_utf8_lossy(&bytes)))
}

/// `file` is the absolute path a Write or Edit names, `exists` whether it was there before.
pub fn store_write_violation(file: &str, exists: bool, tool_input: Option<&Value>) -> Option<Violation> {
    let norm = slashed(file);
    let (base, rel) = split_store(&norm)?;
    let refusal = |command: String, why: String, exact| Violation { rel: rel.to_string(), command, why, exact };
    let fixed = fixed(rel).or_else(|| (rel == "ROADMAP.md" && roadmap_generated(base)).then_some((INDEXER, "a generated view")));
    if let Some((command, name)) = fixed {
        return Some(refusal(command.to_string(), format!("{name} is not hand-written"), None));
    }
    let (folder, _) = rel.split_once('/')?;
    let (command, name) = create(folder)?;
    if matches!(rel.rsplit('/').next(), Some("_TEMPLATE.md" | "README.md")) {
        return None;
    }
    if !exists {
        let why = format!("{name} is created by its command, which mints the id and builds the file");
        return Some(refusal(command.to_string(), why, None));
    }
    let verbs = item_verbs(folder)?;
    let why = format!("{name} is changed by its command, which stamps History and refreshes the cache (KIT-D120)");
    let exact = if folder == "tickets" { exact_verb(file, tool_input) } else { None };
    Some(refusal(verbs, why, exact))
}

#[cfg(test)]
mod tests;
