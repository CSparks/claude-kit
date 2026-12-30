//! Makes the supersede links of the active tickets hold on both sides (scripts/reconcile-supersede.mjs). It only ever
//! retires a ticket that such a link names; it takes nothing back.

use std::collections::{HashMap, HashSet};
use std::fs;

use kit_base::{jstext, whole_write, Env};

use super::heads::heads;
use super::text_error;
use crate::cache::similar::similar;
use crate::js::pattern;
use crate::tickets::frontmatter::{field, set_field, split_frontmatter};
use crate::tickets::id_utils::compare_ids;

const RETIRED: &str = "superseded";

struct Active {
    id: String,
    path: String,
    fm: String,
}

fn active(cache: &str, folder: &str) -> Vec<Active> {
    let named = |head: super::heads::Head| {
        let fm = head.fm.clone()?;
        Some(Active { id: head.id(&fm)?, path: head.path, fm })
    };
    heads(cache, folder).into_iter().filter_map(named).collect()
}

/// Lower case, letters and digits only, single spaces: two titles are the same work only when these are equal.
fn title_key(title: &str) -> String {
    let words = title.to_lowercase();
    let words = pattern!(r"[^a-z\d\s]").replace_all(&words, " ");
    let words = pattern!(r"\s+").replace_all(&words, " ");
    jstext::trim(&words).to_string()
}

fn write_block(path: &str, change: impl FnOnce(&str) -> String) -> Result<(), String> {
    let text = String::from_utf8_lossy(&fs::read(path).map_err(text_error(path))?).into_owned();
    let Some(parts) = split_frontmatter(&text) else { return Ok(()) };
    whole_write::write(path, format!("{}{}{}{}", parts.open, change(parts.fm), parts.close, parts.rest)).map_err(text_error(path))
}

/// Of the tickets with one identical title the lowest id retires one other, when the database's own search finds that one
/// by the title too. A ticket that already retires another is left to the maintainer.
pub fn link_identical_titles(env: &Env, cache: &str, folder: &str) -> Result<Vec<String>, String> {
    let mut groups: Vec<(String, Vec<Active>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for ticket in active(cache, folder) {
        if field(&ticket.fm, "status") == RETIRED || !field(&ticket.fm, "superseded_by").is_empty() {
            continue;
        }
        let title = title_key(&field(&ticket.fm, "title"));
        if title.is_empty() {
            continue;
        }
        let key = pattern!(r"^([A-Za-z]+)-").captures(&ticket.id).map_or_else(String::new, |found| found[1].to_string());
        let group = *at.entry(format!("{key} {title}")).or_insert_with(|| {
            groups.push((title, Vec::new()));
            groups.len() - 1
        });
        groups[group].1.push(ticket);
    }
    let mut changed = Vec::new();
    for (title, mut members) in groups.into_iter().filter(|(_, members)| members.len() > 1) {
        members.sort_by(|a, b| compare_ids(&a.id, &b.id));
        let survivor = &members[0];
        if !field(&survivor.fm, "supersedes").is_empty() {
            continue;
        }
        let Ok(found) = similar(env, "tickets", &[], &field(&survivor.fm, "title")) else { continue };
        let found: HashSet<String> = found.into_iter().map(|hit| hit.id).collect();
        let Some(loser) = members[1..].iter().find(|member| found.contains(&member.id)) else { continue };
        write_block(&survivor.path, |fm| set_field(fm, "supersedes", &loser.id))?;
        changed.push(format!("auto-dedup: {} supersedes {} (auto-dedup: identical title \"{title}\", detector-confirmed)", survivor.id, loser.id));
    }
    Ok(changed)
}

/// Writes the missing half of every supersede link between two active tickets and retires the older one.
pub fn make_consistent(cache: &str, folder: &str) -> Result<Vec<String>, String> {
    let mut tickets: Vec<Active> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for ticket in active(cache, folder) {
        // Of two files with one id the later one counts.
        match at.get(&ticket.id) {
            Some(&known) => tickets[known] = ticket,
            None => {
                at.insert(ticket.id.clone(), tickets.len());
                tickets.push(ticket);
            }
        }
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut known = HashSet::new();
    for ticket in &tickets {
        for (newer, older) in [(ticket.id.clone(), field(&ticket.fm, "supersedes")), (field(&ticket.fm, "superseded_by"), ticket.id.clone())] {
            if !newer.is_empty() && !older.is_empty() && newer != older && known.insert((newer.clone(), older.clone())) {
                pairs.push((newer, older));
            }
        }
    }
    let before: Vec<String> = tickets.iter().map(|ticket| ticket.fm.clone()).collect();
    let mut changed = Vec::new();
    let set = |tickets: &mut [Active], at: usize, key: &str, value: &str| tickets[at].fm = set_field(&tickets[at].fm, key, value);
    for (newer, older) in pairs {
        let Some(&old) = at.get(&older) else { continue };
        if let Some(&new) = at.get(&newer).filter(|new| field(&tickets[**new].fm, "supersedes").is_empty()) {
            set(&mut tickets, new, "supersedes", &older);
            changed.push(format!("reconcile-supersede: {newer}.supersedes = {older} (reciprocal)"));
        }
        if field(&tickets[old].fm, "superseded_by") != newer {
            set(&mut tickets, old, "superseded_by", &newer);
            changed.push(format!("reconcile-supersede: {older}.superseded_by = {newer} (reciprocal)"));
        }
        if field(&tickets[old].fm, "status") != RETIRED {
            set(&mut tickets, old, "status", RETIRED);
            changed.push(format!("reconcile-supersede: {older}.status -> {RETIRED}"));
        }
    }
    for (ticket, _) in tickets.iter().zip(&before).filter(|(ticket, before)| ticket.fm != **before) {
        write_block(&ticket.path, |_| ticket.fm.clone())?;
    }
    Ok(changed)
}
