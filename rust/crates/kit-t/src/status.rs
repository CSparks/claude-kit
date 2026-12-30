//! Moving a ticket to another status (scripts/t/status.mjs): every refusal comes before the first write.

use std::fs;

use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::cache::trail::{clip, trail, Ancestor, SELF};
use kit_store::command::Call;
use kit_store::js::iso_string;
use kit_store::store_writes::move_as_verb;
use kit_store::tickets::frontmatter::{list_field, set_field};
use kit_store::tickets::lapse_rule::{human_aliases, lapse_note, lapse_verdict, HUMAN_MARK, LAPSE_LABEL};
use kit_store::tickets::md_body::{append_under_section, stamp};

use crate::config::Config;
use crate::item_file::{find, Item};
use crate::pattern::pattern;
use crate::{config, thrown, usage, Done, Stop, Task};

const DONE: &str = "done";
const REVIEW: &str = "review";
const TRAIL_LINES: usize = 5;
const GIST_UNITS: usize = 80;

/// `2026-06-10T13:42:07Z`.
pub fn seconds_iso(now_ms: i64) -> String {
    format!("{}Z", &iso_string(now_ms)[..19])
}

pub fn is_sha(text: &str) -> bool {
    pattern!(r"(?i)^[0-9a-f]{7,40}$").is_match(text)
}

fn with_label(fm: &str, label: &str, wanted: bool) -> String {
    let mut labels = list_field(fm, "labels");
    if labels.iter().any(|held| held == label) == wanted {
        return fm.to_string();
    }
    if wanted {
        labels.push(label.to_string());
    } else {
        labels.retain(|held| held != label);
    }
    set_field(fm, "labels", &format!("[{}]", labels.join(", ")))
}

/// A ticket with commits recorded goes back to `todo` only with a word on what is left.
fn remaining(id: &str, state: &str, text: &str, given: Option<&str>) -> Result<Option<String>, String> {
    let landed = pattern!(r"(?m)^- \[\d{4}-\d{2}-\d{2} \d{2}:\d{2}\] \(landed\) [0-9a-f]{7,40}\b").find_iter(text).count();
    if state != "todo" || landed == 0 {
        return Ok(None);
    }
    match given.map(trim).filter(|given| !given.is_empty()) {
        Some(given) => Ok(Some(format!("remaining after {landed} landed commit(s): {given}"))),
        None => Err(format!("{id}: {landed} landed commit(s) are recorded in its History — say what is left: re-run with --remaining \"<what is still to build>\"")),
    }
}

struct Move {
    from: String,
    remaining: Option<String>,
}

fn checked(task: &Task, config: &Config, item: &Item, id: &str, state: &str) -> Result<Move, String> {
    if !item.has_front {
        return Err(format!("{id}: no frontmatter block to update"));
    }
    let is = |list: &[String]| list.iter().any(|known| known == state);
    if !is(&config.flow) && !is(&config.off_board) && !is(&config.human_only) {
        return Err(format!("{id}: '{state}' is not a known status (flow: {}; off-board: {})", config.flow.join(", "), config.off_board.join(", ")));
    }
    let from = Some(item.field("status")).filter(|status| !status.is_empty()).unwrap_or_else(|| "—".to_string());
    let text = item.text();
    let remaining = remaining(id, state, &text, task.flags.raw("remaining"))?;
    let lapsed = task.flags.is_given("lapsed");
    if lapsed {
        if state != DONE || from != REVIEW {
            return Err(format!("{id}: --lapsed only moves a ticket review → done (this is {from} → {state})"));
        }
        let humans = human_aliases(&resolve_user(&task.call.env, task.registry.user.as_str()), &[]);
        let verdict = lapse_verdict(&text, task.call.now_ms, &humans);
        if !verdict.eligible {
            return Err(format!("{id}: not lapsable — {}", verdict.reason));
        }
    }
    let uat = Some(item.field("uat")).filter(|uat| !uat.is_empty()).unwrap_or_else(|| config.uat.clone());
    let closes_uat = state == DONE && uat == "required";
    if !lapsed && (is(&config.human_only) || closes_uat) && !task.flags.is_given("human") {
        let why = if closes_uat { format!("uat=required for {id}") } else { format!("'{state}' is human_only") };
        return Err(format!("{id}: {why} — re-run with --human once the maintainer has said it works (KIT-D125)"));
    }
    if let Some(sha) = task.flags.text("fixedCommit").filter(|sha| !is_sha(sha)) {
        return Err(format!("--fixed-commit '{sha}' is not a sha"));
    }
    Ok(Move { from, remaining })
}

/// Moves the item's file to `folder`.
fn moved(call: &Call, item: &Item, folder: &str) -> Result<(), String> {
    let to = jspath::join(Style::native(), &[folder, &item.file]);
    fs::create_dir_all(folder).and_then(|()| move_as_verb(&call.env, &item.path, &to, call.now_ms)).map_err(|why| format!("{to}: {why}"))
}

/// The lines on where an item came from, and whether it came from anything.
fn told(ancestors: &[Ancestor]) -> (Vec<String>, bool) {
    let ancestors: Vec<&Ancestor> = ancestors.iter().filter(|one| one.rel != SELF).collect();
    if ancestors.is_empty() {
        return (vec!["  (no antecedents — this item points at nothing upstream)".to_string()], false);
    }
    let line = |one: &&Ancestor| format!("  {} ({}, via {}) — {}{}", one.id, one.store, one.rel, clip(&one.summary, GIST_UNITS), if one.more { " ✎" } else { "" });
    let mut lines: Vec<String> = ancestors.iter().take(TRAIL_LINES).map(line).collect();
    if ancestors.len() > TRAIL_LINES {
        lines.push(format!("  +{} more — q trail <id>", ancestors.len() - TRAIL_LINES));
    }
    (lines, true)
}

/// Work that starts is told where it came from; one that came from nothing is told so, or stopped where the project asks it.
fn show_trail(task: &mut Task, id: &str) -> Done {
    task.level();
    task.say(format!("trail: {id}"));
    let Ok(ancestors) = trail(&task.call.env, id) else {
        task.say("  (trail unavailable — the work-item database does not answer)");
        return Ok(());
    };
    let (lines, has_any) = told(&ancestors);
    task.say(lines.join("\n"));
    if has_any {
        return Ok(());
    }
    let how = format!("Link it: t link {id} link <decision-or-ticket-id> (or parent/regressed_from/supersedes).");
    if let Some(reason) = task.flags.text("noTrailCheck") {
        let said = format!("  ⚠ {id}: no antecedent — proceeding on --no-trail-check: {reason}");
        task.warn(said);
    } else if config::blocks_without_trail(&task.ai()) {
        return Err(thrown(format!(
            "{id}: no outbound antecedent link — provenance.gate is 'block' (KIT-D028).\n{how}\nDeliberate exception: --no-trail-check \"<reason>\"."
        )));
    } else {
        task.warn(format!("  ⚠ {id}: no outbound antecedent link (KIT-D028). {how}"));
    }
    Ok(())
}

pub fn status(task: &mut Task) -> Done {
    let (id, state) = (task.word(0).to_string(), task.word(1).to_string());
    if id.is_empty() || state.is_empty() {
        return Err(Stop::misused(usage::STATUS));
    }
    if state == "doing" {
        show_trail(task, &id)?;
    }
    let done = set(task, &id, &state).map_err(thrown)?;
    task.refresh();
    task.say(format!("status: {id} {} → {state}{}", done.from, if done.is_archived { " (archived)" } else { "" }));
    if let Some(warning) = done.fix_warning(&id) {
        task.warn(format!("  ⚠ {warning}"));
    }
    Ok(())
}

/// Every refusal [`set`] has, with nothing written: for a caller that writes something else first.
pub fn check(task: &Task, id: &str, state: &str) -> Result<(), String> {
    let config = config::read(&task.ai());
    checked(task, &config, &find(&task.root, id)?, id, state)?;
    if state == DONE { config.archive_folder(&task.ai()).map(drop) } else { Ok(()) }
}

pub struct Set {
    from: String,
    kind: String,
    is_archived: bool,
    /// The item is a bug, it is done now, and no commit is named that fixed it.
    is_fix_unnamed: bool,
}

impl Set {
    pub fn from(&self) -> &str {
        &self.from
    }

    pub fn is_archived(&self) -> bool {
        self.is_archived
    }

    pub fn fix_warning(&self, id: &str) -> Option<String> {
        self.is_fix_unnamed.then(|| {
            format!("set fixed_commit on this {}: t status {id} done --fixed-commit <sha> (or t link {id} fixed_commit <sha>) — regression tracking needs the fixing commit", self.kind)
        })
    }
}

/// Puts the ticket in the state and its file where that belongs. The board and the database are the caller's to bring level.
pub fn set(task: &Task, id: &str, state: &str) -> Result<Set, String> {
    let config = config::read(&task.ai());
    let mut item = find(&task.root, id)?;
    let Move { from, remaining } = checked(task, &config, &item, id, state)?;
    let (now, lapsed) = (task.call.now_ms, task.flags.is_given("lapsed"));
    let is_reopened = from == DONE && state != DONE;
    let is_archived = state == DONE && !item.archived && item.store == "tickets";
    let destination = if is_archived {
        Some(config.archive_folder(&task.ai())?)
    } else {
        (is_reopened && item.archived).then(|| jspath::join(Style::native(), &[&task.ai(), "tickets"]))
    };
    let kind = item.field("type");
    let fixed = task.flags.text("fixedCommit");
    let is_fix_unnamed = state == DONE && (kind == "bug" || kind == "regression") && item.field("fixed_commit").is_empty() && fixed.is_none();

    item.fm = set_field(&set_field(&item.fm, "status", state), "updated", &seconds_iso(now));
    if lapsed {
        item.fm = with_label(&item.fm, LAPSE_LABEL, true);
    }
    if is_reopened {
        item.fm = with_label(&item.fm, LAPSE_LABEL, false);
    }
    if let Some(sha) = fixed {
        item.fm = set_field(&item.fm, "fixed_commit", sha);
    }
    let mark = if lapsed { format!(" — {}", lapse_note()) } else if task.flags.is_given("human") { format!(" {HUMAN_MARK}") } else { String::new() };
    let at = stamp(now);
    let note = task.flags.text("note").map(str::to_string);
    let lines = std::iter::once(format!("(status) {from} → {state}{mark}")).chain(note.into_iter().chain(remaining).map(|said| format!("(comment) {said}")));
    for line in lines {
        item.rest = append_under_section(&item.rest, "History", &format!("- [{at}] {line}"));
    }
    item.save(task.call)?;
    if let Some(folder) = destination {
        moved(task.call, &item, &folder)?;
    }
    Ok(Set { from, kind, is_archived, is_fix_unnamed })
}
