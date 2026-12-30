//! `cap`: writes down one thought in a second, from anywhere in a project (scripts/cap.mjs). A capture is a file in the inbox
//! of the project it is meant for, a record under `resolved/` with `--done`, and a ticket at once when it is a fault or a wish
//! for the kit itself.
//!
//! The receipt is printed as soon as the item is written, and again after the lines on related tickets, so it is the last line.

mod args;
mod duplicates;
mod target;
mod usage;

use std::sync::PoisonError;

use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::paths;
use kit_store::cache::fill::{hydrate, lock_wait_ms, Wanted};
use kit_store::command::{file_error, Answer, Call, Stop};
use kit_store::dispatch::inbox_rulings::is_ruling;
use kit_store::dispatch::ruling_messages::ruling_demand;
use kit_store::js::iso_string;
use kit_store::questions::js::utf16_prefix;
use kit_store::registry::{read_registry, registry_path, Registry};
use kit_store::session_identity::{identity_block, normalize_topic, read_identity, write_identity, Patch};
use kit_store::store_writes::write_new_as_verb;
use kit_store::unbounded::{no_store_message, resolve_store_root};
use kit_t::filing::{self, Filing};
use kit_t::{lapsed, refused, slug, turn, unserved_line};
use sha1::{Digest, Sha1};

use args::Typed;
use target::Target;

/// The item is on disk, so its row waits only this long for another writer of the database.
const REFRESH_WAIT_MS: u64 = 750;
const DAY_LETTERS: usize = 10;
const MINUTES: std::ops::Range<usize> = 11..16;
const SESSION_UNITS: usize = 8;
const HASH_BYTES: usize = 4;
/// The kinds that are tickets at once in the kit's own store.
const KIT_KINDS: [&str; 2] = ["bug", "feature"];

type Done = Result<(), Stop>;

pub(crate) fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The last line of a call that wrote nothing.
pub(crate) fn refuse(why: impl std::fmt::Display) -> Stop {
    Stop::failed(format!("cap: refused, nothing was written: {why}"))
}

fn failed(why: impl std::fmt::Display) -> Stop {
    Stop::failed(format!("cap: failed, nothing confirmed written: {why}"))
}

fn topic(call: &Call, out: &mut Answer) -> Done {
    let Some(root) = resolve_store_root(&call.cwd, &call.env) else {
        return Err(Stop::failed(format!("cap topic: {}.", no_store_message(&call.cwd, &call.env))));
    };
    let ai = join(&[&root, ".ai"]);
    let held = read_identity(&ai);
    let Some(given) = call.args.get(1) else {
        let session = if held.session.is_empty() { String::new() } else { format!(" (session {})", utf16_prefix(&held.session, SESSION_UNITS)) };
        out.stdout = if held.topic.is_empty() { "topic: (none set) — cap topic <slug>\n".to_string() } else { format!("topic: {}{session}\n", held.topic) };
        return Ok(());
    };
    let topic = normalize_topic(given);
    if topic.is_empty() {
        return Err(Stop::failed(format!("cap topic: '{given}' has no slug characters — use letters, digits, dashes.")));
    }
    write_identity(&ai, Patch { topic: Some(&topic), ..Patch::default() }, call.now_ms);
    let was = if held.topic.is_empty() || held.topic == topic { String::new() } else { format!(" (was {})", held.topic) };
    out.stdout = format!("topic: {topic}{was}\n");
    Ok(())
}

/// Writes an item by `name`, or the next free one, and brings its row of the database level. Returns the name.
fn write_item(call: &Call, out: &mut Answer, folder: &str, name: &str, text: &str) -> Result<String, Stop> {
    std::fs::create_dir_all(folder).map_err(|why| failed(file_error(&why, "mkdir", folder)))?;
    let name = write_new_as_verb(&call.env, folder, name, text, call.now_ms).map_err(|why| failed(file_error(&why, "open", &join(&[folder, name]))))?;
    let Some(root) = paths::store_root(folder) else { return Ok(name) };
    let wanted = Wanted { root: Some(&root), lock_wait_ms: Some(REFRESH_WAIT_MS.min(lock_wait_ms(&call.env))), ..Wanted::default() };
    if let Err(why) = hydrate(&call.env, &call.kit_root, &wanted) {
        out.stderr.push_str(&format!("writeItemFile: hydrate failed for {} — cache may be stale ({why})\n", join(&[folder, &name])));
    }
    Ok(name)
}

/// What makes two captures the same work: the whole text, so two that only begin alike are two tickets.
fn shape(kind: &str, slug: &str, text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit()).filter(|word| !word.is_empty()).collect();
    let digest: String = Sha1::digest(words.join(" ").as_bytes()).iter().take(HASH_BYTES).map(|byte| format!("{byte:02x}")).collect();
    format!("cap:{kind}:{slug}:{digest}")
}

/// The ticket of a fault or a wish for the kit, aimed at the kit's own store. The receipt, and the ticket's id.
fn kit_ticket(call: &Call, typed: &Typed, target: &Target, kind: &str, text: &str, slug: &str) -> Option<(String, String)> {
    let kit = kit_store::tickets::kit_bugs::kit_store_root(&call.env)?;
    let real = |folder: &str| jspath::realpath(folder).map(|path| path.to_lowercase());
    if !KIT_KINDS.contains(&kind) || real(&join(&[&kit, ".ai"]))? != real(&target.ai)? {
        return None;
    }
    let apart = if typed.apart.is_empty() { String::new() } else { format!("\n\nChecked as possible duplicates and judged different work (--not-dup): {}", typed.apart.join(", ")) };
    let filing = Filing {
        shape: &shape(kind, slug, text),
        title: text,
        detail: &format!("{text}{apart}"),
        project: &jspath::basename(Style::native(), &call.cwd),
        kind,
        is_asked: true,
    };
    // One that cannot be filed is kept in the inbox instead.
    let filed = filing::file(call, &filing).ok().flatten()?;
    let again = if filed.is_new { "" } else { ", already open — recorded again" };
    Some((format!("filed {} (kit-{kind}{again}) -> {}/tickets{}", filed.id, target.name, target.mark()), filed.id))
}

/// The receipt, the lines on related tickets with the receipt under them again, then `last`.
fn receipt(call: &Call, registry: &Registry, target: &Target, out: &mut Answer, said: &Said) {
    let Said { receipt, text, apart, last } = said;
    out.stdout.push_str(&format!("{receipt}\n"));
    call.tell(out);
    let is_project = jspath::basename(Style::native(), &target.ai) == ".ai";
    let mut tickets = lapsed::tickets(&target.ai, is_project);
    let mut lines = Vec::new();
    if is_project {
        let root = jspath::dirname(Style::native(), &target.ai);
        let (reopened, why) = lapsed::reopen(call, registry, &root, &tickets, text, apart);
        out.stderr.push_str(&why);
        if !reopened.is_empty() {
            tickets = lapsed::tickets(&target.ai, false);
        }
        lines = reopened;
    }
    lines.extend(duplicates::lines(call, &target.ai, text, apart, tickets));
    if !lines.is_empty() {
        lines.push(receipt.clone());
    }
    lines.extend(last.clone());
    lines.iter().for_each(|line| out.stdout.push_str(&format!("{line}\n")));
}

struct Said {
    receipt: String,
    text: String,
    /// The ids that are no duplicates: those he named, and the item itself.
    apart: Vec<String>,
    last: Option<String>,
}

fn capture(call: &Call, registry: &Registry, out: &mut Answer) -> Done {
    let typed = args::parse(call)?;
    let target = target::of(call, registry, &typed)?;
    let mut words = target.words.clone();
    let mut kind = String::new();
    if words.len() > 1 && kit_t::classifications(&target.ai).contains(&words[0]) {
        kind = words.remove(0);
    }
    if typed.has_file && words.len() > 1 {
        return Err(refuse("give the text as words or with --file, not both"));
    }
    if let Some(other) = &target.also {
        let alias = if other.key.is_empty() { &other.name } else { &other.key }.to_lowercase();
        out.stderr.push_str(&format!(
            "cap: this text {} but is being captured into {} (cwd). If that is the wrong store, re-run: cap --project {alias} …\n",
            target.also_names(),
            target.name
        ));
    }

    let turn = turn(&jspath::dirname(Style::native(), &target.ai));
    let _held = turn.lock().unwrap_or_else(PoisonError::into_inner);
    let (iso, text) = (iso_string(call.now_ms), trim(&words.join(" ")).to_string());
    let slug = slug(&text, "capture");
    let name = format!("{}-{}-{slug}.md", &iso[..DAY_LETTERS], iso[MINUTES].replacen(':', "", 1));
    let held = read_identity(&target.ai);
    let identity = identity_block(&held.topic, &held.session);
    let (tag, typed_as) = if kind.is_empty() { (String::new(), String::new()) } else { (format!("({kind}) "), format!(" ({kind})")) };

    if typed.is_done {
        let name = write_item(call, out, &join(&[&target.ai, "resolved"]), &name, &format!("{tag}{text}\nresolved: {iso}\n{identity}"))?;
        out.stdout = format!("resolved{typed_as} -> {}/resolved/{name}{}\n", target.name, target.mark());
        return Ok(());
    }
    let mut apart = typed.apart.clone();
    if let Some((line, id)) = kit_ticket(call, &typed, &target, &kind, &text, &slug) {
        apart.push(id);
        receipt(call, registry, &target, out, &Said { receipt: line, text, apart, last: None });
        return Ok(());
    }
    let body = format!("{tag}{text}");
    let name = write_item(call, out, &join(&[&target.ai, "inbox"]), &name, &format!("{body}\n{identity}"))?;
    let user = resolve_user(&call.env, registry.user.as_str());
    let last = is_ruling(&body, &user).then(|| ruling_demand(name.trim_end_matches(".md")));
    let line = format!("captured{typed_as} -> {}/inbox/{name}{}", target.name, target.mark());
    receipt(call, registry, &target, out, &Said { receipt: line, text, apart, last });
    Ok(())
}

fn act(call: &Call, out: &mut Answer) -> Done {
    if call.args.first().is_some_and(|first| first == "--help" || first == "-h") {
        out.stdout = usage::ALL.to_string();
        return Ok(());
    }
    let registry = read_registry(&registry_path(&call.env));
    if let Some(refused) = refused("cap", call, &registry) {
        *out = refused;
        return Ok(());
    }
    out.stderr = unserved_line(call);
    if call.args.is_empty() {
        out.stderr.push_str(&format!("{}\n", usage::ALL));
        return Err(refuse("no text to capture"));
    }
    if call.args[0] == "topic" && call.args.len() <= 2 {
        return topic(call, out);
    }
    capture(call, &registry, out)
}

/// The answer to one `cap` command line.
pub fn run(call: &Call) -> Option<Answer> {
    let mut out = Answer::default();
    match act(call, &mut out) {
        Ok(()) => Some(out),
        Err(Stop::HandOver) => None,
        Err(Stop::Ended { code, said }) => {
            out.stderr.push_str(&said);
            Some(Answer { code, ..out })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_the_whole_text_whatever_its_marks() {
        assert_eq!(shape("bug", "x", "The door, sticks!"), shape("bug", "x", " the DOOR sticks"));
        assert_ne!(shape("bug", "x", "The door sticks"), shape("bug", "x", "The door sticks when wet"));
    }
}
