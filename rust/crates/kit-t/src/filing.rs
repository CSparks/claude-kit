//! A fault or a missing part of the kit as a ticket of the kit's own store (scripts/kit-bug.mjs, scripts/asked-again.mjs).
//! One ticket is open for each shape; the same shape again is a line on it.

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::stat_cache::{cache_dir, path_key, stat_cached, stat_markdown_files};
use kit_store::command::Call;
use kit_store::questions::js::{collapse_space, utf16_prefix};
use kit_store::store_writes::append_as_verb;
use kit_store::tickets::check_fault::is_storeless_test;
use kit_store::tickets::frontmatter::{field, set_field, split_frontmatter};
use kit_store::tickets::kit_bugs::kit_store_root;
use kit_store::tickets::md_body::{append_under_section, stamp};
use serde_json::{json, Value};

use crate::item_file::{read, write};
use crate::new::{write_ticket, Wish};
use crate::pattern::pattern;
use crate::{cap_text, config};

const FEATURE: &str = "feature";
/// How much of a text the line on an open ticket quotes.
const QUOTED_UNITS: usize = 300;
const DAY_LETTERS: usize = 10;

pub struct Filing<'a> {
    /// What makes two filings the same work.
    pub shape: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
    /// The project it was seen in.
    pub project: &'a str,
    /// `bug` or `feature`.
    pub kind: &'a str,
    /// A person asked, so the same shape again raises the ticket.
    pub is_asked: bool,
}

pub struct Filed {
    pub id: String,
    /// False: the ticket was open already and has one more line.
    pub is_new: bool,
}

fn shape_of(path: &str) -> Value {
    let Ok(text) = read(path) else { return Value::Null };
    let shape = pattern!(r"(?m)^kit-bug-shape:\s*([^\n\r]+)$").captures(&text).map(|found| trim(&found[1]).to_string());
    json!({ "shape": shape, "closed": pattern!(r"(?m)^status:\s*(?:review|done|superseded)\b").is_match(&text) })
}

/// The file of the open ticket of a shape.
fn open_ticket(call: &Call, root: &str, shape: &str) -> Option<String> {
    let folder = jspath::join(Style::native(), &[root, ".ai", "tickets"]);
    let files = stat_markdown_files(&folder, |name| name.starts_with('_') || name == "INDEX.md");
    let rows = stat_cached(&cache_dir(&call.env, &call.kit_root), &format!("kit-shapes-{}", path_key(&folder)), &files, shape_of);
    let at = rows.iter().position(|row| row["shape"] == shape && row["closed"] == false)?;
    Some(files[at].path.clone())
}

/// The block with `key` set, put after the line of `after` when it is new.
fn set_after(front: &str, key: &str, value: &str, after: &str) -> String {
    let starts = |line: &&str, key: &str| line.strip_prefix(key).is_some_and(|rest| rest.starts_with(':'));
    let anchor = front.split('\n').find(|line| starts(line, after)).filter(|_| !front.split('\n').any(|line| starts(&line, key)));
    match anchor {
        Some(line) => front.replacen(line, &format!("{line}\n{key}: {value}"), 1),
        None => set_field(front, key, value),
    }
}

/// What one more ask made of a ticket.
pub(crate) struct Asked {
    pub times: u64,
    /// The priority before and after.
    pub from: String,
    pub to: String,
}

/// One more ask for a ticket: it is counted, and the priority goes up a step.
pub(crate) fn ask_again(call: &Call, path: &str, reference: &str, priorities: &[String]) -> Result<Asked, String> {
    let text = read(path)?;
    let parts = split_frontmatter(&text).ok_or_else(|| format!("asked-again: no frontmatter in {path}"))?;
    let asked = field(parts.fm, "asked").parse::<u64>().ok().filter(|asked| *asked > 0).unwrap_or(1) + 1;
    let from = field(parts.fm, "priority");
    let higher = priorities.iter().position(|known| *known == from).and_then(|at| at.checked_sub(1)).map(|at| &priorities[at]);
    let mut front = set_after(parts.fm, "asked", &asked.to_string(), "priority");
    if let Some(to) = higher {
        front = set_after(&front, "priority", to, "status");
    }
    let at = stamp(call.now_ms);
    let body = append_under_section(parts.rest, "History", &format!("- [{at}] (asked again) {} — {reference}", &at[..DAY_LETTERS]));
    write(call, path, &format!("{}{front}{}{body}", parts.open, parts.close))?;
    Ok(Asked { times: asked, to: higher.unwrap_or(&from).clone(), from })
}

fn seen_again(call: &Call, root: &str, path: &str, filing: &Filing, place: &str) -> Result<Filed, String> {
    let text = read(path)?;
    let quoted = utf16_prefix(&collapse_space(trim(filing.detail)), QUOTED_UNITS);
    let said = format!("seen again{place}: {quoted}");
    if !text.contains(&said) {
        let line = format!("- [{}] (comment) {said}\n", stamp(call.now_ms));
        append_as_verb(&call.env, path, &line, call.now_ms).map_err(|why| why.to_string())?;
    }
    if filing.is_asked {
        let priorities = config::read(&jspath::join(Style::native(), &[root, ".ai"])).priorities;
        ask_again(call, path, filing.shape, &priorities)?;
    }
    let id = pattern!(r"(?m)^id:\s*(\S+)").captures(&text).map_or_else(String::new, |found| found[1].to_string());
    Ok(Filed { id, is_new: false })
}

fn new_ticket(call: &Call, root: &str, filing: &Filing, place: &str) -> Result<Filed, String> {
    let (title, whole, detail) = (cap_text::title(filing.title), trim(filing.title), trim(filing.detail));
    let lead = if title == whole || detail.starts_with(whole) { String::new() } else { format!("{whole}\n\n") };
    let description = format!(
        "{lead}{detail}\n\nkit-bug-shape: {}\nfirst seen{place}. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).",
        filing.shape
    );
    let (kind, label) = if filing.kind == FEATURE { (FEATURE, "kit-feature") } else { ("bug", "kit-bug") };
    let (id, path) = write_ticket(call, root, &Wish { kind, title: &title, description: &description, ..Wish::default() })?;
    let text = pattern!(r"(?m)^labels: \[\]$").replace(&read(&path)?, regex::NoExpand(&format!("labels: [{label}]"))).into_owned();
    write(call, &path, &text).map(|()| Filed { id, is_new: true })
}

/// Files it, or notes it on the open ticket of its shape. `Ok(None)`: this run files nothing, or there is no kit store.
pub fn file(call: &Call, filing: &Filing) -> Result<Option<Filed>, String> {
    let Some(root) = kit_store_root(&call.env).filter(|_| !is_storeless_test(&call.env) && !is_gate_dry_run(&call.env)) else { return Ok(None) };
    let place = if filing.project.is_empty() { String::new() } else { format!(" in {}", filing.project) };
    match open_ticket(call, &root, filing.shape) {
        Some(path) => seen_again(call, &root, &path, filing, &place),
        None => new_ticket(call, &root, filing, &place),
    }
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_asked_for_again_is_counted_and_goes_up_a_step() {
        let path = std::env::temp_dir().join(format!("kit-t-asked-{}.md", std::process::id())).to_string_lossy().into_owned();
        let env = kit_base::Env::from_pairs([("CLAUDE_KIT_TURN_STATE", format!("{path}-turns").as_str())]);
        let call = Call::new(Vec::new(), String::new(), env, String::new(), 0);
        write(&call, &path, "---\nid: ZZ-T001\nstatus: todo\npriority: medium\nlabels: []\n---\n\n## History\n- one\n").unwrap();
        let priorities = ["critical", "high", "medium"].map(str::to_string);
        for _ in 0..3 {
            ask_again(&call, &path, "cap:bug:x", &priorities).unwrap();
        }
        let text = read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(format!("{path}-turns")).unwrap();
        assert!(text.starts_with("---\nid: ZZ-T001\nstatus: todo\npriority: critical\nasked: 4\nlabels: []\n---\n"), "{text}");
        assert_eq!(text.matches("(asked again)").count(), 3);
    }
}
