//! Typed links between items (scripts/t/link.mjs). A supersede link stands in both files and retires the older ticket; taking
//! it away gives that ticket its former status back.

use kit_store::command::Call;
use kit_store::tickets::frontmatter::{list_field, set_field};
use kit_store::tickets::md_body::{append_under_section, stamp};

use crate::item_file::{find, find_with_front, Item};
use crate::pattern::pattern;
use crate::status::is_sha;
use crate::{thrown, Done, Stop, Task};

const RETIRED: &str = "superseded";
const RESTORED: &str = "todo";
const SUPERSEDES: &str = "supersedes";
const SUPERSEDED_BY: &str = "superseded_by";

enum Points {
    Item,
    Commit,
}

/// Each relation, what it points at, and the field that holds many of them.
const RELATIONS: [(&str, Points, Option<&str>); 7] = [
    (SUPERSEDES, Points::Item, None),
    (SUPERSEDED_BY, Points::Item, None),
    ("regressed_from", Points::Item, None),
    ("parent", Points::Item, None),
    ("link", Points::Item, Some("links")),
    ("causing_commit", Points::Commit, None),
    ("fixed_commit", Points::Commit, None),
];

fn names(between: &str) -> String {
    RELATIONS.map(|(name, ..)| name).join(between)
}

/// The list field of the relation; an error when `target` is not what it points at.
pub fn check(verb: &str, rel: &str, target: &str) -> Result<Option<&'static str>, String> {
    let Some((_, points, list)) = RELATIONS.iter().find(|(name, ..)| *name == rel) else {
        return Err(format!("t {verb}: unknown rel '{rel}' (one of: {})", names(", ")));
    };
    match points {
        Points::Item if !pattern!(r"^[A-Za-z][A-Za-z0-9]*-[A-Za-z]?\d+$").is_match(target) => Err(format!("t {verb}: '{target}' is not an id-shaped target for {rel}")),
        Points::Commit if !is_sha(target) => Err(format!("t {verb}: '{target}' is not a sha for {rel}")),
        _ => Ok(*list),
    }
}

/// The two ids of a supersede link, whichever side was named.
fn pair<'a>(id: &'a str, rel: &str, target: &'a str) -> (&'a str, &'a str) {
    if rel == SUPERSEDES { (id, target) } else { (target, id) }
}

fn log(item: &mut Item, now_ms: i64, said: &str) {
    item.rest = append_under_section(&item.rest, "History", &format!("- [{}] {said}", stamp(now_ms)));
}

fn set_list(item: &mut Item, field: &str, values: &[String]) {
    item.fm = set_field(&item.fm, field, &format!("[{}]", values.join(", ")));
}

/// Writes the link into the item, and its other side for a supersede link.
pub fn link(call: &Call, root: &str, id: &str, rel: &str, target: &str) -> Result<(), String> {
    let list = check("link", rel, target)?;
    let mut item = find_with_front(root, id)?;
    if let Some(field) = list {
        let mut held = list_field(&item.fm, field);
        if !held.iter().any(|one| one == target) {
            held.push(target.to_string());
            set_list(&mut item, field, &held);
        }
        return item.save(call);
    }
    if rel != SUPERSEDES && rel != SUPERSEDED_BY {
        item.fm = set_field(&item.fm, rel, target);
        return item.save(call);
    }
    let (newer, older) = pair(id, rel, target);
    let (mut new, mut old) = (find(root, newer)?, find_with_front(root, older)?);
    if !new.has_front {
        return Err(format!("{newer}: no frontmatter block"));
    }
    new.fm = set_field(&new.fm, SUPERSEDES, older);
    new.save(call)?;
    let prior = Some(old.field("status")).filter(|status| !status.is_empty()).unwrap_or_else(|| RESTORED.to_string());
    old.fm = set_field(&set_field(&old.fm, SUPERSEDED_BY, newer), "status", RETIRED);
    log(&mut old, call.now_ms, &format!("(status) {prior} → {RETIRED} (by {newer})"));
    old.save(call)
}

/// The status a retired ticket had before.
fn prior_status(rest: &str) -> String {
    let held = pattern!(r"\(status\) (\S+) → superseded\b").captures_iter(rest).map(|found| found[1].to_string());
    held.filter(|status| status != RETIRED && status != "—").last().unwrap_or_else(|| RESTORED.to_string())
}

fn unlink_supersede(call: &Call, root: &str, newer: &str, older: &str) -> Result<(), String> {
    let (mut new, mut old) = (find(root, newer)?, find(root, older)?);
    let (forward, back) = (new.field(SUPERSEDES) == older, old.field(SUPERSEDED_BY) == newer);
    if !forward && !back {
        return Err(format!("t unlink: {newer} does not supersede {older} — no such link to remove"));
    }
    if forward {
        new.fm = set_field(&new.fm, SUPERSEDES, "");
        new.save(call)?;
    }
    if back {
        old.fm = set_field(&old.fm, SUPERSEDED_BY, "");
        let mut said = format!("(unlink) {SUPERSEDED_BY} {newer}");
        if old.field("status") == RETIRED {
            let status = prior_status(&old.rest);
            old.fm = set_field(&old.fm, "status", &status);
            said.push_str(&format!("; status {RETIRED} → {status}"));
        }
        log(&mut old, call.now_ms, &said);
        old.save(call)?;
    }
    Ok(())
}

fn unlink(call: &Call, root: &str, id: &str, rel: &str, target: &str) -> Result<(), String> {
    let list = check("unlink", rel, target)?;
    if rel == SUPERSEDES || rel == SUPERSEDED_BY {
        let (newer, older) = pair(id, rel, target);
        return unlink_supersede(call, root, newer, older);
    }
    let mut item = find_with_front(root, id)?;
    let mut held = list.map(|field| list_field(&item.fm, field)).unwrap_or_else(|| vec![item.field(rel)]);
    if !held.iter().any(|one| one == target) {
        return Err(format!("t unlink: {id} is not linked {rel} {target} — no such link to remove"));
    }
    match list {
        Some(field) => {
            held.retain(|one| one != target);
            set_list(&mut item, field, &held);
        }
        None => item.fm = set_field(&item.fm, rel, ""),
    }
    log(&mut item, call.now_ms, &format!("(unlink) {rel} {target}"));
    item.save(call)
}

pub fn act(task: &mut Task, verb: &str) -> Done {
    let [id, rel, target] = [0, 1, 2].map(|at| task.word(at).to_string());
    if id.is_empty() || rel.is_empty() || target.is_empty() {
        return Err(Stop::misused(format!("usage: t {verb} <id> <rel> <target>   (rel: {})", names(" | "))));
    }
    let change = if verb == "link" { link } else { unlink };
    change(task.call, &task.root, &id, &rel, &target).map_err(thrown)?;
    task.refresh();
    let sides = if rel == SUPERSEDES || rel == SUPERSEDED_BY {
        let (newer, older) = pair(&id, &rel, &target);
        format!(" ({newer}.{SUPERSEDES}, {older}.{SUPERSEDED_BY})")
    } else {
        String::new()
    };
    task.say(format!("{verb}: {id} {rel} {target}{sides}"));
    Ok(())
}
