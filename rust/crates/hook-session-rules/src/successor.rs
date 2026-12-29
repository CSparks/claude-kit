//! An agent that retires with a Handoff block leaves its ticket's work to a successor (hooks/lib/successor.mjs). The
//! handoff is the record that work is open; a dispatch citing the ticket after the retirement is the successor. An `Err`
//! is where the JavaScript throws.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::Env;
use kit_broker::red_run::ticket_notes;
use kit_broker::slots::iso_time::date_parse;
use kit_store::cache::{project_items, Item, Query};
use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::dispatch::Row;
use kit_store::frameworks::dispatch_readonly::owns_work;
use kit_store::tickets::model_tag::Definitions;
use regex::Regex;
use serde_json::Value;

use crate::{Host, JS_SPACE};

pub const NO_SUCCESSOR_MARKER: &str = "no successor owed";

const WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const ID_PREFIX_UNITS: usize = 8;
const HANDOFF_LABEL_COUNT: usize = 4;

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

static HANDOFF_LABEL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)^[ \t]*[-*]?[ \t]*\**(Jobs|State|Next|Files)\**[ \t]*:"));
static NEXT_LABEL: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[-*{JS_SPACE}]*\**(?i-u:Next)\**[ \t]*:[ \t]*")));
/// A Handoff heading; its group is the rest of the line, where the agent's id stands.
static HANDOFF_HEAD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)(?:^|[\r\x{2028}\x{2029}])[ \t]*(?:#{1,6}[ \t]*|\*\*)?(?i-u:Handoff)([^\n]*)$"));
static NOTHING_OWED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i-u)^(?:none(?-u:\b)|nothing(?-u:\b)|no (?:successor|further|more)(?-u:\b)|n/a(?-u:\b)|stop(?:ped)?[ \t]*(?:[.;,:()-]|$))")
});

/// The status closes the ticket.
pub fn is_closed(status: &str) -> bool {
    status == "review" || status == "done"
}

/// The live ticket as the database holds it, with its file's path, asked once an event. A store that does not exist holds
/// none.
type LiveTicket = Result<Option<(Item, String)>, String>;

fn ticket_key(root: &str, id: &str) -> String {
    format!("{root}\0{id}")
}

fn live_ticket(env: &Env, root: &str, id: &str) -> LiveTicket {
    env.once("live-ticket", &ticket_key(root, id), |env| env.timed("any.ticket", || find_live_ticket(env, root, id)))
}

fn has_tickets(root: &str) -> bool {
    std::path::Path::new(&jspath::join(Style::native(), &[root, ".ai", "tickets"])).exists()
}

/// Of the rows the database holds for `id`, the live one.
fn live_of<'a>(found: &'a [(Item, String)], id: &str) -> Option<&'a (Item, String)> {
    found.iter().find(|(item, _)| item.id == id && item.file.matches('/').count() == 1)
}

fn find_live_ticket(env: &Env, root: &str, id: &str) -> LiveTicket {
    if !has_tickets(root) {
        return Ok(None);
    }
    let query = Query { stores: &["tickets"], ids: &[id], ..Query::default() };
    let found = project_items(env, root, query).map_err(|why| why.to_string())?;
    Ok(live_of(&found, id).cloned())
}

/// Asks the database for every ticket of `ids` in one query and keeps the answers for the event. A database that cannot
/// answer is left to the lookup that needs a ticket.
pub fn prime_tickets(env: &Env, root: &str, ids: &[&str]) {
    // A query that names no id takes every ticket.
    if ids.is_empty() || !has_tickets(root) {
        return;
    }
    let query = Query { stores: &["tickets"], ids, ..Query::default() };
    let Ok(found) = env.timed("any.ticket", || project_items(env, root, query)) else { return };
    for id in ids {
        let _ = env.once("live-ticket", &ticket_key(root, id), |_| LiveTicket::Ok(live_of(&found, id).cloned()));
    }
}

/// The live ticket file's text, `None` when there is no live file, read once an event: every ended worker that cites the
/// ticket asks for it.
pub fn ticket_text(env: &Env, root: &str, id: &str) -> Result<Option<String>, String> {
    env.once("live-ticket-text", &format!("{root}\0{id}"), |env| read_ticket_text(env, root, id))
}

fn read_ticket_text(env: &Env, root: &str, id: &str) -> Result<Option<String>, String> {
    let Some((_, file)) = live_ticket(env, root, id)? else { return Ok(None) };
    match std::fs::read(&file) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        // Moved to the archive since the database was filled.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{file}: {error}")),
    }
}

/// The live ticket's status, `None` when archived or unknown.
pub fn open_ticket_status(env: &Env, root: &str, id: &str) -> Result<Option<String>, String> {
    Ok(live_ticket(env, root, id)?.map(|(item, _)| item.status).filter(|status| !status.is_empty()))
}

pub(crate) fn field<'a>(row: &'a Row, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn either(row: &Row, first: &str, second: &str) -> String {
    let value = field(row, first);
    if value.is_empty() { field(row, second).to_string() } else { value.to_string() }
}

pub fn retired_at(row: &Row) -> String {
    either(row, "ts", "firstSeen")
}

pub(crate) fn first_seen(row: &Row) -> String {
    either(row, "firstSeen", "ts")
}

pub(crate) fn cites(row: &Row, ticket: &str) -> bool {
    row.get("tickets").and_then(Value::as_array).is_some_and(|all| all.iter().any(|t| t == ticket))
}

pub fn recent(row: &Row, now_ms: i64) -> bool {
    date_parse(&retired_at(row)).is_some_and(|at| now_ms - at <= WINDOW_MS)
}

/// The row's agent carries ticket work that can be left open.
pub(crate) fn owning(root: &str, row: &Row, host: Host) -> bool {
    owns_work(&Definitions { env: host.env, kit_root: host.kit_root }, root, &Value::Object(row.clone()))
}

/// A later work-owning row cites the ticket.
pub fn succeeded(root: &str, rows: &[Row], row: &Row, ticket: &str, since: &str, host: Host) -> bool {
    rows.iter().any(|other| {
        other.get("id") != row.get("id") && cites(other, ticket) && !jstext::cmp_utf16(&first_seen(other), since).is_lt() && owning(root, other, host)
    })
}

fn id_prefix(agent_id: &str) -> String {
    let units: Vec<u16> = agent_id.encode_utf16().take(ID_PREFIX_UNITS).collect();
    String::from_utf16_lossy(&units)
}

/// The `Jobs:`, `State:`, `Next:`, `Files:` lines of that agent's Handoff block.
pub fn handoff_lines(env: &Env, root: &str, ticket: &str, agent_id: &str) -> Result<Vec<String>, String> {
    let notes = ticket_notes(env, root, ticket)?.unwrap_or_default();
    Ok(block_lines(&notes, agent_id))
}

fn block_lines(notes: &str, agent_id: &str) -> Vec<String> {
    let id = id_prefix(agent_id).to_ascii_lowercase();
    let names_it = |head: &regex::Captures| head.get(1).is_some_and(|rest| rest.as_str().to_ascii_lowercase().contains(&id));
    let Some(found) = HANDOFF_HEAD.captures_iter(notes).find(names_it).and_then(|head| head.get(0)) else { return Vec::new() };
    notes[found.end()..].split('\n').filter(|line| HANDOFF_LABEL.is_match(line)).take(HANDOFF_LABEL_COUNT).map(|line| jstext::trim(line).to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prompt asks once for each ended agent and ticket, so an ask compiles nothing.
    #[test]
    fn the_block_of_each_of_many_agents_is_read_within_the_time_of_a_prompt() {
        let notes = "intro\n## Handoff (agent AB12cd34)\nState: half\n- **Next**: nothing\n".to_string();
        let started = std::time::Instant::now();
        for n in 0..1000 {
            assert!(block_lines(&notes, &format!("{n:08x}ff")).is_empty());
        }
        assert_eq!(block_lines(&notes, "ab12CD34ff00"), ["State: half", "- **Next**: nothing"]);
        for text in ["\r**Handoff** for ab12cd34\nJobs: j1", "Handoff Handoff ab12cd34 done\nJobs: j1", "  ### handoff x ab12cd34\r\nJobs: j1"] {
            assert_eq!(block_lines(text, "ab12cd34"), ["Jobs: j1"], "{text:?}");
        }
        for text in ["a Handoff ab12cd34\nJobs: j1", "Handoff\nab12cd34\nJobs: j1"] {
            assert!(block_lines(text, "ab12cd34").is_empty(), "{text:?}");
        }
        assert!(started.elapsed() < std::time::Duration::from_millis(100), "{:?}", started.elapsed());
    }
}

/// The tickets the row was dispatched for: those its task label names, else all it cites.
pub fn dispatched_tickets(row: &Row) -> Vec<String> {
    let all: Vec<String> = row.get("tickets").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let named: Vec<String> = tickets_cited(field(row, "task")).into_iter().filter(|t| all.contains(t)).collect();
    if named.is_empty() { all } else { named }
}

/// The handoff owes nothing: its Next says so, or the ticket records `no successor owed [agent <id>]`.
pub fn handoff_closed(env: &Env, root: &str, ticket: &str, agent_id: &str) -> Result<bool, String> {
    let prefix = id_prefix(agent_id);
    let text = ticket_text(env, root, ticket)?.unwrap_or_default();
    if text.split('\n').any(|line| line.contains(NO_SUCCESSOR_MARKER) && line.contains(&prefix)) {
        return Ok(true);
    }
    let lines = handoff_lines(env, root, ticket, agent_id)?;
    Ok(lines.iter().find(|line| NEXT_LABEL.is_match(line)).is_some_and(|next| NOTHING_OWED.is_match(&NEXT_LABEL.replace(next, ""))))
}
