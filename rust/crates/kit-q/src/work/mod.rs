//! The verbs about work items: what is open, what happened, what an item came from. Most are one question to the
//! database, which is brought level with the store files first; the ones that ask what it does not hold read the files of
//! the caller's project.

pub mod governing;
pub mod graph;
pub mod help;
pub mod inbox;
pub mod listing;
pub mod open;
pub mod recent;
pub mod scan;
pub mod scope;
pub mod topics;
pub mod verify;

use kit_store::cache::select::{select, Record};
use kit_store::cache::similar::{terms, HITS};
use kit_store::command::Answer;
use kit_store::js::regex;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

use crate::ctx::Ctx;
use crate::fts::bring_level;
use crate::Stop;

/// The statuses of an item still to be done.
const OPEN: [&str; 3] = ["todo", "doing", "review"];
/// The mark of an item with more to read than its line.
const MORE: &str = "✎";

/// The verbs, each with the options it takes beside the general ones.
const VERBS: &[(&str, &[&str])] = &[
    ("open", &["--status", "--limit"]),
    ("inbox", &["--older-than"]),
    ("confirmations", &["--older-than"]),
    ("recent", &["--limit"]),
    ("similar", &["--store", "--scopes"]),
    ("trail", &[]),
    ("orphans", &[]),
    ("rundown", &[]),
    ("governing", &[]),
    ("drift", &[]),
    ("mentions", &[]),
    ("children", &[]),
    ("backlinks", &[]),
    ("by-commit", &[]),
    ("doc-trail", &[]),
    ("topics", &[]),
    ("topic", &[]),
    ("next-id", &[]),
    ("regressions", &[]),
    ("supersedes", &[]),
    ("integrity", &[]),
    ("verify", &[]),
    ("sql", &[]),
];
/// The verbs whose scope word may be given as `--scope` or `--project`.
const SCOPED: [&str; 9] = ["open", "inbox", "confirmations", "orphans", "rundown", "recent", "regressions", "supersedes", "verify"];

static READS: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^\s*(select|with|pragma|explain)\b"));
/// The settings of the database that name a folder, which it then opens.
static NAMES_A_FOLDER: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^\s*(explain\s+)?pragma\b[\s\S]*store_directory"));
static SIMILAR_OPTION: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*--(store|scopes)\s+(\S+)\s*"));

/// One call, asked from the project at `root`.
pub struct Asked<'a> {
    pub ctx: &'a Ctx,
    pub args: &'a [String],
    pub root: &'a str,
}

impl Asked<'_> {
    fn scope(&self, word: Option<&str>) -> String {
        scope::resolve(self.ctx, word, self.root)
    }

    fn select(&self, sql: &str, params: &[&str]) -> Result<Vec<Record>, Stop> {
        select(&self.ctx.env, sql, params).map_err(Stop::message)
    }
}

fn text_of<'a>(row: &'a Record, name: &str) -> &'a str {
    row.get(name).and_then(Value::as_str).unwrap_or_default()
}

pub fn is_verb(verb: &str) -> bool {
    VERBS.iter().any(|(name, _)| *name == verb)
}

/// How a call was put, beside its words.
pub struct How<'a> {
    pub json: bool,
    /// The files are read in place of the database.
    pub no_db: bool,
    /// The store the caller named with `--root`.
    pub forced_root: Option<&'a str>,
    pub now_ms: i64,
}

fn sql(asked: &Asked) -> Result<Value, Stop> {
    let statement = asked.args.join(" ");
    if !READS.is_match(&statement) || NAMES_A_FOLDER.is_match(&statement) {
        return Err(Stop::message("only read-only SQL (SELECT/WITH/PRAGMA/EXPLAIN) — the cache is never written back."));
    }
    asked.select(&statement, &[]).map(|rows| Value::Array(rows.into_iter().map(Value::Object).collect()))
}

/// Items of one store that share words with a proposed title, best match first.
fn similar(asked: &Asked) -> Result<Value, Stop> {
    let (mut text, mut store, mut scopes) = (asked.args.join(" "), "tickets".to_string(), Vec::new());
    while let Some(found) = SIMILAR_OPTION.captures(&text) {
        if &found[1] == "store" {
            store = found[2].to_string();
        } else {
            scopes = found[2].split(',').map(|key| key.trim().to_uppercase()).filter(|key| !key.is_empty()).collect();
        }
        text = text[found[0].len()..].to_string();
    }
    let words = terms(&text).join(" OR ");
    if words.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let only = if scopes.is_empty() { String::new() } else { format!(" AND i.scope IN ({})", vec!["?"; scopes.len()].join(",")) };
    let statement = format!(
        "SELECT i.id, i.type, i.status, i.title, -rank AS score FROM items_fts f JOIN items i ON i.id = f.id
         WHERE items_fts MATCH ? AND i.store = ? AND i.archived = 0 AND i.status <> 'superseded'{only} ORDER BY rank LIMIT {HITS}"
    );
    let params: Vec<&str> = [words.as_str(), store.as_str()].into_iter().chain(scopes.iter().map(String::as_str)).collect();
    asked.select(&statement, &params).map(|rows| Value::Array(rows.into_iter().map(Value::Object).collect()))
}

/// What the files alone answer; `None` for a verb the database answers.
fn from_files(asked: &Asked, verb: &str) -> Option<Result<Value, Stop>> {
    Some(match verb {
        "governing" => Ok(governing::governing(asked)),
        "drift" => Ok(governing::drift(asked)),
        "mentions" => scan::mentions(asked),
        "topics" => Ok(topics::topics(asked)),
        "topic" => Ok(topics::topic(asked)),
        _ => return None,
    })
}

fn from_database(asked: &Asked, verb: &str, now_ms: i64) -> Result<Value, Stop> {
    match verb {
        "open" => open::open(asked),
        "inbox" => inbox::inbox(asked, None, now_ms),
        "confirmations" => inbox::inbox(asked, Some(inbox::CONFIRMATION_DAYS), now_ms),
        "recent" => recent::recent(asked, now_ms),
        "similar" => similar(asked),
        "trail" => graph::trail(asked),
        "orphans" => graph::orphans(asked),
        "rundown" => graph::rundown(asked),
        "children" => graph::about(asked, graph::CHILDREN),
        "backlinks" => graph::about(asked, graph::BACKLINKS),
        "by-commit" => graph::about(asked, graph::BY_COMMIT),
        "doc-trail" => graph::about(asked, graph::HISTORY),
        "next-id" => graph::next_id(asked),
        "regressions" => graph::regressions(asked),
        "supersedes" => graph::supersedes(asked),
        "integrity" => graph::integrity(asked),
        "sql" => sql(asked),
        _ => Err(Stop::HandOver),
    }
}

/// Answers `verb` from the project at `root`. An option it does not take is filed as a gap, which the JavaScript does.
pub fn answer(ctx: &Ctx, verb: &str, args: &[String], root: &str, how: &How) -> Result<Answer, Stop> {
    let options = VERBS.iter().find(|(name, _)| *name == verb).map(|(_, options)| *options).ok_or(Stop::HandOver)?;
    let args = if SCOPED.contains(&verb) { scope::placed_last(ctx, args)? } else { args.to_vec() };
    if args.iter().any(|arg| crate::entry::is_long_option(arg) && !options.contains(&arg.as_str())) {
        return Err(Stop::HandOver);
    }
    let asked = Asked { ctx, args: &args, root };
    let printed = |answer: Value| Answer { stdout: listing::printed(&answer, how.json), ..Answer::default() };
    if verb == "verify" {
        return verify::verify(&asked, how.forced_root, how.json);
    }
    if let Some(answer) = from_files(&asked, verb) {
        return answer.map(printed);
    }
    if how.no_db {
        return Err(Stop::HandOver);
    }
    let notes = bring_level(ctx, how.forced_root)?;
    let stderr = notes.iter().map(|note| format!("{note}\n")).collect();
    from_database(&asked, verb, how.now_ms).map(|answer| Answer { stderr, ..printed(answer) })
}
