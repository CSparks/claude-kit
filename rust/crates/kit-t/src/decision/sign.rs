//! A decision that signs work marks the tickets it names (scripts/t-sign.mjs): `signed_by:` on each, and a line in its History.

use kit_store::command::Call;
use kit_store::tickets::frontmatter::{field, set_field, split_frontmatter};
use kit_store::tickets::md_body::{append_under_section, stamp};

use super::amends::{ids, joined};
use super::STORE;
use crate::item_file::{find, read, write};
use crate::pattern::pattern;
use crate::{key_of, usage, Done, Stop, Task};

const SIGNED_BY: &str = "signed_by";
const SIGNS: &str = "signs";

/// The ids of a list, each a ticket of the store.
pub fn checked(root: &str, list: &str) -> Result<Vec<String>, String> {
    let ids = ids(list);
    match ids.iter().find(|id| find(root, id).is_err()) {
        Some(missing) => Err(format!("ticket {missing} is not in the store; --signs names tickets that exist")),
        None => Ok(ids),
    }
}

/// Marks the tickets. One the decision signed before gets no second line.
pub fn mark(call: &Call, root: &str, decision: &str, tickets: &[String]) -> Result<(), String> {
    for id in tickets {
        let mut ticket = find(root, id)?;
        if !ticket.has_front {
            return Err(format!("{id}: no frontmatter block to update"));
        }
        let before = ticket.field(SIGNED_BY);
        if !ids(&before).iter().any(|held| held == decision) {
            ticket.rest = append_under_section(&ticket.rest, "History", &format!("- [{}] (signed) {decision} signs this ticket", stamp(call.now_ms)));
        }
        ticket.fm = set_field(&ticket.fm, SIGNED_BY, &joined(&before, decision));
        ticket.save(call)?;
    }
    Ok(())
}

/// The tickets named by a text that says it signs work.
pub fn unsigned(root: &str, text: &str) -> Vec<String> {
    let key = key_of(root);
    if key.is_empty() || !pattern!(r"(?i)\bsign(?:s|ed|ing)\b").is_match(text) {
        return Vec::new();
    }
    let mut named: Vec<String> = Vec::new();
    for found in kit_store::js::regex(&format!(r"\b{key}-T\d+\b")).find_iter(text) {
        if !named.iter().any(|id| id == found.as_str()) {
            named.push(found.as_str().to_string());
        }
    }
    named.retain(|id| find(root, id).is_ok());
    named
}

/// Signs `list` by a decision that is there, and returns the ids.
fn sign_tickets(task: &Task, decision: &str, list: &str) -> Result<Vec<String>, String> {
    if !pattern!(r"^[A-Za-z][A-Za-z0-9]*-D\d+$").is_match(decision) {
        return Err(format!("t sign: '{decision}' is not a decision id (KEY-D###)"));
    }
    let in_store = |path: &String| path.split(['/', '\\']).rev().nth(1) == Some(STORE);
    let path = task.item_path(decision).filter(in_store).ok_or_else(|| format!("t sign: no decision {decision} in the store"))?;
    let tickets = checked(&task.root, list)?;
    if tickets.is_empty() {
        return Err(usage::SIGN.trim_start_matches("usage: ").to_string());
    }
    let text = read(&path)?;
    let parts = split_frontmatter(&text).ok_or_else(|| format!("t sign: {decision} has no frontmatter block"))?;
    mark(task.call, &task.root, decision, &tickets)?;
    let front = set_field(parts.fm, SIGNS, &joined(&field(parts.fm, SIGNS), &tickets.join(" ")));
    write(task.call, &path,&format!("{}{front}{}{}", parts.open, parts.close, parts.rest))?;
    Ok(tickets)
}

pub fn sign(task: &mut Task) -> Done {
    let (decision, list) = (task.word(0).to_string(), task.words(1));
    if decision.is_empty() || task.rest.len() < 2 {
        return Err(Stop::misused(usage::SIGN));
    }
    let tickets = sign_tickets(task, &decision, &list).map_err(Stop::failed)?;
    task.refresh();
    task.say(format!("sign: {decision} signed {}", tickets.join(", ")));
    Ok(())
}
