//! `t decide`: a draft becomes the store's next decision (scripts/t-decide.mjs). Everything is checked before an id is taken,
//! so a refused draft uses none up.
//!
//! A draft has a frontmatter block with `title:` and, if wanted, `summary:`, `date:`, `supersedes:`, `amends:`, `source:`,
//! `implemented_by:`, `no_work:`, `signs:` and `id:`, and a body with a **Decision:** and a **Why:** paragraph.

use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_store::command::file_error;
use kit_store::t_session::decision_note::{note_decision, DECIDED};
use kit_store::tickets::frontmatter::{field, scalar, split_frontmatter};

use super::labels::label_paragraphs;
use super::mirror::mirror;
use super::quotes::{attribution_problem, rejected_answer_problem};
use super::related::{listed, related, restated, restated_refusal, same_refusal};
use super::support::{marked, marked_decision, marked_title, title_problem, told, DECISION};
use super::{amends, body_of, cut, folder, is_date, is_named, names, sign, today, STORE};
use crate::item_file::write;
use crate::pattern::pattern;
use crate::reserve::Ids;
use crate::{cap_text, inbox, thrown, usage, Done, Stop, Task};

const SLUG_LETTERS: usize = 64;
pub const WHY: &str = "**Why:**";
const RULE_STEP: &str = "RULES: if this is a tooling or process rule he stated, it goes into the rule register the same turn: `t rule \"<what to do, one line>\" --id <name> --topic <topic> --source <this id>` in the claude-kit checkout, looked up by default, or shown when its work begins with --act <act> (q rules kit); from another project `cap feature \"rule: <rule>\" --project claude-kit` and dispatch the kit agent.";

struct Draft {
    title: String,
    summary: String,
    date: String,
    supersedes: String,
    amends: String,
    source: String,
    implemented_by: String,
    no_work: String,
    signs: String,
    id: String,
    body: String,
}

fn draft(text: &str, user: &str) -> Result<Draft, String> {
    let parts = split_frontmatter(text).filter(|parts| !parts.fm.is_empty()).ok_or("the draft needs a --- frontmatter block")?;
    let of = |key: &str| kit_base::jstext::trim(&field(parts.fm, key)).to_string();
    let draft = Draft {
        title: of("title"),
        summary: of("summary"),
        date: of("date"),
        supersedes: of("supersedes"),
        amends: of("amends"),
        source: of("source"),
        implemented_by: of("implemented_by"),
        no_work: of("no_work"),
        signs: of("signs"),
        id: of("id"),
        body: body_of(parts.rest).to_string(),
    };
    if draft.title.is_empty() {
        return Err("title: is required".to_string());
    }
    for label in [DECISION, WHY] {
        if !draft.body.contains(label) {
            return Err(format!("the body needs a {label} paragraph"));
        }
    }
    if !draft.date.is_empty() && !is_date(&draft.date) {
        return Err(format!("date '{}' is not YYYY-MM-DD", draft.date));
    }
    let problem = attribution_problem(&draft.source, &draft.body, user)
        .or_else(|| rejected_answer_problem(&draft.body))
        .or_else(|| title_problem(&draft.title, &draft.body));
    problem.map_or(Ok(draft), Err)
}

/// What the decision is built by and what it replaces, from the draft and the command line.
struct Links {
    implemented_by: String,
    no_work: String,
    supersedes: String,
    amends: String,
}

fn links(task: &Task, draft: &Draft) -> Result<Links, String> {
    let or = |flag: &str, own: &str| task.flags.text(flag).unwrap_or(own).to_string();
    let (implemented_by, no_work) = (or("ticket", &draft.implemented_by), or("noWork", &draft.no_work));
    if !implemented_by.is_empty() && !no_work.is_empty() {
        return Err("--ticket and --no-work are exclusive: a decision is built by a ticket or needs no work".to_string());
    }
    let is_there = |id: &str| task.item_path(id).is_some();
    if !implemented_by.is_empty() && !is_there(&implemented_by) {
        return Err(format!("ticket {implemented_by} is not in the store; create it first (t new) or use --no-work \"<why>\""));
    }
    let added = task.flags.text("supersedes").unwrap_or_default();
    if let Some(missing) = amends::ids(added).iter().find(|id| !is_there(id)) {
        return Err(format!("supersedes {missing}, which is not in the store"));
    }
    let supersedes = if amends::ids(added).is_empty() { draft.supersedes.clone() } else { amends::joined(&draft.supersedes, added) };
    let amended = amends::joined(&draft.amends, task.flags.text("amends").unwrap_or_default());
    amends::check(&amended, "", is_there)?;
    Ok(Links { implemented_by, no_work, supersedes, amends: amended })
}

/// Takes the id the draft names, exactly: a reference written against the draft never points at another decision.
fn claim(ids: &Ids, folder: &str, wanted: &str) -> Result<String, String> {
    let number = pattern!(r"-D(\d+)$").captures(wanted).and_then(|found| found[1].parse::<u64>().ok());
    let Some(number) = number.filter(|_| !ids.key.is_empty() && wanted.starts_with(&format!("{}-D", ids.key))) else {
        return Err(format!("id '{wanted}' is not a {}-D### id", ids.key));
    };
    if names(folder)?.iter().any(|file| is_named(file, wanted)) {
        return Err(format!("{wanted} already exists in {folder}"));
    }
    if number <= ids.highest() {
        return Err(format!("{wanted} is at or below the store's highest decision id; drop id: to take the next one"));
    }
    let got = ids.above(number - 1)?;
    if got == wanted { Ok(got) } else { Err(format!("{wanted} is reserved by another creator (the next free is {got}); drop id: or pick another")) }
}

fn file_name(id: &str, title: &str) -> String {
    let slug = cap_text::slug_within(title, "decision", SLUG_LETTERS);
    format!("{id}-{}.md", slug.strip_suffix('-').unwrap_or(&slug))
}

/// A recorded decision.
struct Recorded {
    id: String,
    path: String,
    /// The line of the session's anchor, or why it has none.
    note: Result<String, String>,
    unsigned: Vec<String>,
    mirrored: Result<Option<String>, String>,
}

/// `t decide: ` stands before the refusals of the draft; those of the inbox and of the files stand alone.
fn own(why: String) -> String {
    format!("t decide: {why}")
}

fn record(task: &mut Task, text: &str, draft: &Draft) -> Result<Recorded, String> {
    let (root, now) = (task.root.clone(), task.call.now_ms);
    let links = links(task, draft).map_err(own)?;
    let signed = sign::checked(&root, &format!("{} {}", draft.signs, task.flags.text("signs").unwrap_or_default())).map_err(own)?;
    let apart = task.flags.list("notDup");
    let addressed = [amends::ids(&links.supersedes), amends::amended(&links.amends), apart.clone()].concat();
    match restated(task, text, &addressed) {
        Ok(found) if !found.is_empty() => return Err(restated_refusal(&found)),
        Ok(_) => {}
        Err(why) => task.warn(format!("t decide: not checked whether an earlier decision says the same: {why}")),
    }
    let notes = inbox::notes(&root, &task.flags.list("from"))?;

    let (folder, ai) = (folder(&root), task.ai());
    std::fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
    let ids = Ids::of(task.call, &ai, &root, STORE);
    let id = if draft.id.is_empty() { ids.next()? } else { claim(&ids, &folder, &draft.id).map_err(own)? };
    let path = jspath::join(Style::native(), &[&folder, &file_name(&id, &draft.title)]);
    if kit_base::local_files::exists(&path) {
        return Err(own(format!("{path} already exists")));
    }
    let (title, summary, decision) = (marked_title(&draft.title, &draft.body), marked(&draft.summary, &draft.body), marked_decision(&label_paragraphs(&draft.body)));
    if let Some(told) = told("t decide", &[&title, &summary, &decision]) {
        task.warn(told);
    }
    let date = if draft.date.is_empty() { today(now) } else { draft.date.clone() };
    let mut head = format!(
        "id: {id}\ntitle: {}\nsummary: {}\ndate: {date}\nsupersedes: {}\nsource: {}\nimplemented_by: {}\nno_work: {}",
        scalar(&title.text), scalar(&summary.text), links.supersedes, scalar(&draft.source), links.implemented_by, scalar(&links.no_work)
    );
    for (key, value) in [("amends", links.amends), ("signs", amends::joined(&signed.join(" "), ""))].into_iter().filter(|(_, value)| !value.is_empty()) {
        head.push_str(&format!("\n{key}: {value}"));
    }
    let checked = if apart.is_empty() { String::new() } else { format!("\n\n**Checked, not duplicates:** {}", apart.join(", ")) };
    write(task.call, &path, &format!("---\n{head}\n---\n\n{}{checked}\n", decision.text))?;

    // The decision is recorded from here on: what fails after it is told and stops nothing.
    if let Err(why) = sign::mark(task.call, &root, &id, &signed) {
        task.warn(format!("t decide: {id} is recorded, but not every ticket it signs is marked ({why}). Run: t sign {id} {}", signed.join(" ")));
    }
    for note in &notes {
        if let Err(why) = inbox::to_triaged(task.call, &ai, note) {
            task.warn(format!("t decide: {id} is recorded, but the note {note} is still in the inbox ({why}). Run: t triage {note} --skip"));
        }
    }
    let unsigned = if signed.is_empty() { sign::unsigned(&root, &format!("{} {} {}", draft.title, draft.summary, draft.body)) } else { Vec::new() };
    let mirrored = mirror(task, &path);
    let note = note_decision(&root, DECIDED, &id, &title.text, now, &task.call.env);
    Ok(Recorded { id, path, note, unsigned, mirrored })
}

pub fn decide(task: &mut Task) -> Done {
    let Some(text) = task.file_text()? else { return Err(Stop::misused(usage::DECIDE)) };
    let user = resolve_user(&task.call.env, task.registry.user.as_str());
    let draft = draft(&text, &user).map_err(|why| thrown(own(why)))?;
    cut("t decide", &text).into_iter().for_each(|line| task.warn(line));
    task.level();
    let found = related(task, &draft.title).unwrap_or_else(|why| {
        task.warn(format!("t decide: not checked whether an earlier decision has a title like this one: {why}"));
        Vec::new()
    });
    for line in listed(&found) {
        task.say(line);
    }
    let addressed = [task.flags.list("notDup"), amends::ids(task.flags.text("supersedes").unwrap_or_default()), amends::ids(&draft.supersedes)].concat();
    let same: Vec<&str> = found.iter().filter(|one| one.is_same && !addressed.contains(&one.id)).map(|one| one.id.as_str()).collect();
    if !same.is_empty() {
        return Err(Stop::failed(same_refusal(&draft.title, &same)));
    }

    let Recorded { id, path, note, unsigned, mirrored } = record(task, &text, &draft).map_err(thrown)?;
    task.refresh();
    let path = task.relative(&path);
    task.say(format!("decide: {id} -> {path}"));
    if let Ok(line) = &note {
        task.say(line);
    }
    if !unsigned.is_empty() {
        task.say(format!("this decision says it signs work and names {}: mark them signed with  t sign {id} {}  (KIT-T1820)", unsigned.join(", "), unsigned.join(" ")));
    }
    if pattern!(r"(?m)^\*\*Maintainer:\*\*").is_match(&text) {
        task.say(RULE_STEP);
    }
    match mirrored {
        Ok(Some(ticket)) => task.say(format!("mirrored: {id} -> {ticket} in the framework store (KIT-T943)")),
        Ok(None) => {}
        Err(why) => task.warn(format!("mirror failed ({why}): file the framework ticket by hand and add promoted: <id> to {id}")),
    }
    if let Err(why) = note {
        task.warn(format!("ACTION REQUIRED: the anchor note failed ({why}). The anchor is stale until you run: t session \"decided {id}: <title>\""));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_refused_for_what_it_lacks() {
        const BODY: &str = "**Decision:** Ship it.\n\n**Why:** reuse.";
        let why = |text: String| draft(&text, "ann").err().unwrap_or_default();
        assert_eq!(why(BODY.to_string()), "the draft needs a --- frontmatter block");
        assert_eq!(why(format!("---\nsummary: x\n---\n{BODY}")), "title: is required");
        assert_eq!(why("---\ntitle: x\n---\n**Why:** x".to_string()), "the body needs a **Decision:** paragraph");
        assert_eq!(why("---\ntitle: x\n---\n**Decision:** x".to_string()), "the body needs a **Why:** paragraph");
        assert_eq!(why(format!("---\ntitle: x\ndate: 1/2/2026\n---\n{BODY}")), "date '1/2/2026' is not YYYY-MM-DD");
        assert!(why(format!("---\ntitle: x\nsource: ann\n---\n{BODY}")).starts_with("source 'ann' names the maintainer"));
        let whole = draft(&format!("---\r\ntitle: \"A b\"\r\nid: ZZ-D1\r\n---\r\n\r\n{BODY} \r\n"), "ann").ok().unwrap();
        assert_eq!((whole.title.as_str(), whole.id.as_str(), whole.body.as_str()), ("A b", "ZZ-D1", &*format!("\r\n{BODY}")));
    }

    #[test]
    fn a_file_name_ends_in_a_letter() {
        assert_eq!(file_name("ZZ-D1", &format!("{} b", "a".repeat(SLUG_LETTERS - 1))), format!("ZZ-D1-{}.md", "a".repeat(SLUG_LETTERS - 1)));
        assert_eq!(file_name("ZZ-D1", "…"), "ZZ-D1-decision.md");
    }
}
