//! A capture that says the same as a ticket closed without his word opens that ticket again (scripts/lapsed-reopen.mjs,
//! KIT-D107). The tickets are read from their files, so a busy database holds nothing up.

use std::collections::{BTreeSet, HashMap};
use std::fs;

use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_store::cache::similar::terms;
use kit_store::command::Call;
use kit_store::registry::Registry;
use kit_store::tickets::frontmatter::{field, list_field, split_frontmatter};
use kit_store::tickets::lapse_rule::LAPSE_LABEL;

use crate::args::Flags;
use crate::{comments, config, status, Task};

/// How many words of a title a capture has to share, what part of the title that is, and how many of them are rare.
const SHARED_TERMS: usize = 3;
const TITLE_SHARE: f64 = 0.75;
const RARE_TERMS: usize = 2;
/// A word in more than this part of all titles says nothing about which ticket is meant.
const RARE_SHARE: f64 = 0.02;
const REOPENED: usize = 3;
const STOPWORDS: &str = "the and for with from that this into over are was not but all any can has have had its our out per via off when then than they them their there these those which while will would should could also only just very more most some such each both been being does done";
const NOT_ITEMS: [&str; 2] = ["_TEMPLATE.md", "INDEX.md"];

/// A ticket file as it stands.
pub struct Ticket {
    pub file: String,
    pub is_archived: bool,
    pub text: String,
}

fn read_folder(folder: &str, is_archived: bool) -> Vec<Ticket> {
    let names = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    names
        .filter(|name| name.ends_with(".md") && !NOT_ITEMS.contains(&name.as_str()))
        .filter_map(|file| {
            let text = String::from_utf8_lossy(&fs::read(jspath::join(Style::native(), &[folder, &file])).ok()?).into_owned();
            Some(Ticket { file, is_archived, text })
        })
        .collect()
}

/// Every ticket of a store, or those not archived alone.
pub fn tickets(ai: &str, with_archive: bool) -> Vec<Ticket> {
    let mut all = read_folder(&jspath::join(Style::native(), &[ai, "tickets"]), false);
    if let Some(folder) = config::read(ai).archive_folder(ai).ok().filter(|_| with_archive) {
        all.extend(read_folder(&folder, true));
    }
    all
}

fn words(text: &str) -> BTreeSet<String> {
    let mut words: BTreeSet<String> = terms(text).into_iter().collect();
    STOPWORDS.split(' ').for_each(|word| {
        words.remove(word);
    });
    words
}

/// The ids of the lapsed tickets whose title the text covers.
fn covered(all: &[Ticket], text: &str) -> Vec<String> {
    let (mut lapsed, mut in_titles, mut total) = (Vec::new(), HashMap::<String, usize>::new(), 0_usize);
    for ticket in all {
        let Some(parts) = split_frontmatter(&ticket.text) else { continue };
        let title = words(&field(parts.fm, "title"));
        total += 1;
        for word in &title {
            *in_titles.entry(word.clone()).or_default() += 1;
        }
        if ticket.text.contains(LAPSE_LABEL) && field(parts.fm, "status") == "done" && list_field(parts.fm, "labels").iter().any(|label| label == LAPSE_LABEL) {
            lapsed.push((field(parts.fm, "id"), title));
        }
    }
    let mine = words(text);
    let most = ((total as f64 * RARE_SHARE) as usize).max(1);
    let is_same = |title: &BTreeSet<String>| {
        let shared: Vec<&String> = title.intersection(&mine).collect();
        let rare = shared.iter().filter(|word| in_titles.get(**word).copied().unwrap_or_default() <= most).count();
        !title.is_empty()
            && shared.len() >= SHARED_TERMS.min(title.len())
            && shared.len() as f64 / title.len() as f64 >= TITLE_SHARE
            && rare >= RARE_TERMS.min(title.len())
    };
    lapsed.into_iter().filter(|(_, title)| is_same(title)).map(|(id, _)| id).collect()
}

/// Opens each lapsed ticket the text is about, with the text as a comment. Gives a line for each, and what went wrong on
/// the way in the second text.
pub fn reopen(call: &Call, registry: &Registry, root: &str, all: &[Ticket], text: &str, apart: &[String]) -> (Vec<String>, String) {
    let ids: Vec<String> = covered(all, text).into_iter().filter(|id| !apart.contains(id)).take(REOPENED).collect();
    if ids.is_empty() {
        return (Vec::new(), String::new());
    }
    let author = resolve_user(&call.env, registry.user.as_str());
    let flags = Flags::of("remaining", "reopened: a new capture collided with this lapsed ticket (KIT-D107)");
    let mut task = Task::inner(call, registry.clone(), root, flags);
    let mut lines = Vec::new();
    for id in ids {
        let done = status::set(&task, &id, "todo").and_then(|_| comments::post(root, &id, &author, text, call.now_ms));
        if let Err(why) = done {
            return (Vec::new(), format!("reopen-on-collision failed, no lapsed ticket was confirmed reopened: {why}\n"));
        }
        lines.push(format!("reopened {id} (KIT-D107)"));
    }
    task.refresh();
    (lines, task.into_answer().stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lapsed_ticket_the_text_covers_is_the_same_work() {
        let ticket = |id: &str, title: &str, labels: &str| Ticket { file: format!("{id}.md"), is_archived: true, text: format!("---\nid: {id}\ntitle: {title}\nstatus: done\nlabels: [{labels}]\n---\n") };
        let all = [
            ticket("ZZ-T001", "The window rattles in strong wind", LAPSE_LABEL),
            ticket("ZZ-T002", "Rain comes back through the roof", ""),
            ticket("ZZ-T003", "The cellar door sticks when wet", LAPSE_LABEL),
        ];
        assert_eq!(covered(&all, "again a strong wind makes the window rattles come back"), ["ZZ-T001"]);
        assert!(covered(&all, "the window and the door").is_empty() && covered(&all, "rain comes back through the roof").is_empty());
    }
}
