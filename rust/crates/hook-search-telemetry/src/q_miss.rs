//! A grep shortly after a `q` that came back empty or failed, for overlapping terms, is filed as a kit bug
//! (hooks/lib/q-miss.mjs, KIT-T286). Filing starts node, on that rare path only.

use std::sync::LazyLock;

use hook_core::Call;
use kit_store::tickets::check_fault::file_tickets;
use kit_store::turn_state::TurnStore;
use regex::Regex;
use serde_json::{json, Value};

const SLOT: &str = "q-miss";
const WINDOW_CALLS: i64 = 5;
const MIN_TERM: usize = 3;
/// The verbs a ticket may name; another first word may be a search term.
const VERBS: [&str; 5] = ["code", "sym", "file", "fts", "show"];

static VALUE_FLAGS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?:^|\s)(?:--(?:path|not-path|type|lang|kind|project|registry|scope|limit|dir|store|status)|-[ABC])(?:=|\s+)(?:"[^"]*"|'[^']*'|\S+)"#)
});
static FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:-{1,2}[a-z][0-9A-Za-z_-]*|[0-9]?>&?[0-9]?)$"));
static FAILED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)\(no results(?-u:\b)|^NOT searched: |^q: "));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

/// The distinct words of at least three characters, lower-cased, in order.
fn words(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.to_lowercase().split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
        if word.len() >= MIN_TERM && !found.iter().any(|held| held == word) {
            found.push(word.to_string());
        }
    }
    found
}

/// The search terms of a q command's argument text: flags and their values are filters, not terms.
fn query_terms(query: &str) -> Vec<String> {
    let valued = VALUE_FLAGS.replace_all(query, " ");
    words(&valued.split_whitespace().filter(|w| !FLAG.is_match(w)).collect::<Vec<_>>().join(" "))
}

fn response_text(response: Option<&Value>) -> String {
    match response {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks.iter().map(|b| response_text(Some(b))).collect::<Vec<_>>().join("\n"),
        Some(Value::Object(map)) => ["stdout", "stderr", "output", "text"].iter().filter_map(|k| map.get(*k)?.as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// Whether a search text carries at least half of the smaller term set.
fn same_terms(terms: &[String], text: &str) -> bool {
    let searched = words(text);
    let shared = searched.iter().filter(|w| terms.contains(w)).count();
    shared > 0 && shared * 2 >= searched.len().min(terms.len())
}

pub fn note_search(call: &Call, turns: &TurnStore, root: &str, row: &Value, project: &str) {
    let text = |key: &str| row[key].as_str().unwrap_or("");
    let state = turns.read(root, SLOT);
    if text("kind") == "q" {
        let output = response_text(call.payload.tool_response());
        if FAILED.is_match(&output) || output.trim().is_empty() {
            let command = format!("q {} {}", text("verb"), text("queryText")).trim().to_string();
            turns.write(root, &json!({ "terms": query_terms(text("queryText")), "cmd": command, "calls": 0 }), SLOT);
        } else if state.is_some() {
            turns.write(root, &json!({}), SLOT);
        }
        return;
    }
    let Some(mut state) = state else { return };
    let terms: Vec<String> = state["terms"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    if terms.is_empty() {
        return;
    }
    let calls = state["calls"].as_i64().unwrap_or(0) + 1;
    if calls > WINDOW_CALLS {
        turns.write(root, &json!({}), SLOT);
        return;
    }
    if !same_terms(&terms, &format!("{} {}", text("pattern"), text("queryText"))) {
        state["calls"] = calls.into();
        turns.write(root, &state, SLOT);
        return;
    }
    turns.write(root, &json!({}), SLOT);
    let command = state["cmd"].as_str().unwrap_or("");
    file_tickets(&call.env, &call.kit_root, &call.cwd, &[ticket(command, project)]);
}

/// Kit tickets are public, so the terms stay in the project's search log.
fn ticket(command: &str, project: &str) -> Value {
    let verb = command.split(' ').nth(1).filter(|verb| VERBS.contains(verb)).unwrap_or("query");
    let title = format!("q gap: a grep followed an empty q {verb} for the same terms");
    json!({
        "shape": format!("q-gap:grep-after-empty-q:{verb}"),
        "title": title,
        "detail": format!("{title}. The terms are not in this public ticket: see the project's search log on that machine."),
        "project": project,
    })
}

#[cfg(test)]
mod tests {
    use super::ticket;

    #[test]
    fn a_ticket_names_the_verb_and_none_of_the_terms() {
        let known = ticket("q code a_secret --path C:/Users/me/x", "repo");
        assert_eq!(known["shape"], "q-gap:grep-after-empty-q:code");
        assert_eq!(ticket("q a_secret", "repo")["shape"], "q-gap:grep-after-empty-q:query");
        for ticket in [known, ticket("q a_secret", "repo")] {
            assert!(!ticket.to_string().contains("secret") && !ticket.to_string().contains("Users"), "{ticket}");
        }
    }
}
