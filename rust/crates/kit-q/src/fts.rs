//! `q fts`: the work items that hold the words asked for, and under them the lines of docs and the definitions in code the
//! same words name (scripts/q-lib.mjs, scripts/q-fts-extras.mjs, scripts/q-decision-hit.mjs).
//!
//! The database is brought level with the store files first, so an item written a moment ago is found.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::local_path::LocalPath;
use kit_base::paths::store_root;
use kit_store::cache::fill::{hydrate, lock_wait_ms, Failure, Filled, Wanted};
use kit_store::cache::search::{search, Hit};
use kit_store::cache::db_path;
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

use crate::ctx::{exists, join, Ctx};
use crate::filter::drop_legacy;
use crate::flags::Flags;
use crate::fts_words::{all_words, any_word, read, Asked};
use crate::index::{Indexes, Source};
use crate::row::{printed, Row};
use crate::verbs::{self, definitions_named, Search};
use crate::{project, Stop};

/// How long a search waits for another program that writes the database, before it reads what is there.
const REFRESH_WAIT_MS: u64 = 750;
const DECISION_SHOWN: usize = 240;
const DOC_LINES: f64 = 5.0;
/// A shorter word is no use against a line of text.
const SHORTEST_WORD: usize = 3;
const BEHIND: &str = "q: another session is rehydrating the cache — answered from its last snapshot; very recent edits may be missing.";
const RELAXED: &str = "q: no item holds every term — showing items with any term, best match first.";

/// The options this verb takes, the general ones apart.
pub const OPTIONS: [&str; 5] = ["--scope", "--project", "--limit", "--any", "--topic"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub text: String,
    /// What the reader is told beside the answer.
    pub notes: Vec<String>,
}

fn locked_out(waited_ms: u64) -> Stop {
    Stop::message(format!(
        "database is locked — another q or session held the store for over {waited_ms}ms; retry shortly, or raise CLAUDE_KIT_Q_LOCK_TIMEOUT_MS."
    ))
}

/// Reads what changed in the stores into the database; the notes say what it could not take in.
pub(crate) fn bring_level(ctx: &Ctx, forced_root: Option<&LocalPath>) -> Result<Vec<String>, Stop> {
    let has_snapshot = exists(&db_path(&ctx.env));
    let budget = lock_wait_ms(&ctx.env);
    let wait = if has_snapshot { budget.min(REFRESH_WAIT_MS) } else { budget };
    match hydrate(&ctx.env, &ctx.kit_root, &Wanted { root: forced_root.map(LocalPath::as_str), lock_wait_ms: Some(wait), ..Wanted::default() }) {
        Ok(Filled::Level { .. }) => Ok(Vec::new()),
        // The machine's database holds nothing of a root it does not know: only a reading of its files answers.
        Ok(Filled::Unregistered) => Err(Stop::HandOver),
        Err(Failure::Locked) if has_snapshot => Ok(vec![BEHIND.to_string()]),
        Err(Failure::Locked) => Err(locked_out(wait)),
        Err(why @ Failure::Unread(_)) => Ok(vec![format!("q: {why}; the answer lacks them.")]),
        Err(why) => Err(Stop::message(why)),
    }
}

fn key_of(root: &str) -> String {
    read_id_config(Path::new(&join(&[root, ".ai"]))).key
}

/// The projects a search covers: the one asked for, else the caller's with the frameworks it uses. None is every project.
fn scopes(ctx: &Ctx, asked: &Asked, root: &LocalPath) -> Result<Vec<String>, Stop> {
    let named = match &asked.project {
        Some(name) => Some(project::scope(ctx, name)?),
        None => asked.scope.clone(),
    };
    if let Some(named) = named {
        return Ok(if named.eq_ignore_ascii_case("all") { Vec::new() } else { vec![named.to_uppercase()] });
    }
    let own = store_root(root.as_str()).map(|root| key_of(&root)).unwrap_or_default();
    if own.is_empty() {
        return Ok(Vec::new());
    }
    let used = ctx.frameworks(root.as_str()).into_iter().map(|framework| key_of(&framework.dir)).filter(|key| !key.is_empty() && *key != own);
    Ok(std::iter::once(own.clone()).chain(used).collect())
}

/// What a decision decided. The words around a match may be of an option it rejected.
fn decided(body: &str) -> Option<String> {
    static PARAGRAPH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)\*\*Decision:\*\*\s*(.*?)(?:\n\s*\n|\z)").expect("a pattern of this crate compiles"));
    let text = PARAGRAPH.captures(body)?[1].split_whitespace().collect::<Vec<_>>().join(" ");
    let units = |text: &str| text.encode_utf16().count();
    if units(&text) <= DECISION_SHOWN {
        return Some(format!("Decision: {text}"));
    }
    let kept: Vec<u16> = text.encode_utf16().take(DECISION_SHOWN - 1).collect();
    Some(format!("Decision: {}…", String::from_utf16_lossy(&kept)))
}

fn is_decision(id: &str) -> bool {
    id.rsplit_once("-D").is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn row(hit: Hit) -> Row {
    let shown = if is_decision(&hit.id) { decided(&hit.body) } else { None }.unwrap_or(hit.excerpt);
    let cells = [("scope", Some(hit.scope)), ("id", Some(hit.id)), ("type", hit.kind), ("status", hit.status), ("title", hit.title), ("hit", Some(shown))];
    Row::nullable(cells.into())
}

/// The first lines of docs and settings that hold every word, whatever its case.
fn doc_lines(search: &Search, query: &str) -> Vec<Row> {
    let words: Vec<&str> = query.split_whitespace().map(|word| word.strip_suffix('*').unwrap_or(word)).collect();
    let words: Vec<&str> = words.into_iter().filter(|word| word.encode_utf16().count() >= SHORTEST_WORD && !matches!(*word, "AND" | "NOT")).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut flags = Flags { limit: DOC_LINES, kinds: Some(vec!["doc".to_string(), "config".to_string()]), fuzzy: true, ..Flags::new() };
    drop_legacy(&mut flags, search.root);
    let text = words.join(" ");
    let rows = verbs::rows("code", &Search { text: &text, flags: &flags, ..*search }).unwrap_or_default();
    rows.into_iter().filter(|row| !row.is_note()).collect()
}

fn section(title: &str, rows: &[Row]) -> String {
    if rows.is_empty() { String::new() } else { format!("{title}\n{}", printed(rows, false)) }
}

/// Answers one call from the project at `root`. A `forced_root` is the one store whose files are read first.
pub fn fts(ctx: &Ctx, args: &[String], root: &LocalPath, forced_root: Option<&LocalPath>, json: bool) -> Result<Found, Stop> {
    let mut notes = bring_level(ctx, forced_root)?;
    let asked = read(&args.join(" "))?;
    let scopes = scopes(ctx, &asked, root)?;
    let find = |expression: &str| search(&ctx.env, expression, &scopes, asked.limit).map_err(|why| Stop::message(why.0));
    let mut hits = find(&if asked.any { any_word(&asked.query) } else { all_words(&asked.query) })?;
    let holds_every_word = !hits.is_empty();
    if hits.is_empty() && !asked.any {
        hits = find(&any_word(&asked.query))?;
        notes.extend((!hits.is_empty()).then(|| RELAXED.to_string()));
    }
    let rows: Vec<Row> = hits.into_iter().map(row).collect();
    let mut text = printed(&rows, json);
    if !json {
        let search = Search { ctx, indexes: &Indexes::default(), root: root.as_str(), source: &Source::Repo, text: "", flags: &Flags::new() };
        if !holds_every_word {
            text += &section("also in docs/config (q code):", &doc_lines(&search, &asked.query));
        }
        text += &section("also in code (q sym):", &definitions_named(&search, &asked.query));
    }
    Ok(Found { text, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decision_shows_what_was_decided() {
        assert_eq!(decided("x\n**Decision:** Use\n  one.\n\n**Rejected:** two").as_deref(), Some("Decision: Use one."));
        assert_eq!(decided("**Rejected:** two"), None);
        let long = decided(&format!("**Decision:** {}", "a".repeat(DECISION_SHOWN + 1))).unwrap();
        assert!(long.ends_with("a…") && long.chars().count() == "Decision: ".len() + DECISION_SHOWN);
        assert!(is_decision("KIT-D249") && !is_decision("KIT-T249") && !is_decision("KIT-D"));
    }
}
