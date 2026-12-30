//! The generated views of a project's tickets (scripts/index-tickets.mjs): `tickets/INDEX.md`, `REGRESSIONS.md`,
//! `SUPERSEDED.md` and, when the project asks for it, `ROADMAP.md`. The ticket files are the source.

mod heads;
mod supersede;
mod views;

use kit_base::clock::Clock;
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::cache_dir;
use kit_base::Env;

use crate::cache::fill::{hydrate, Wanted};
use crate::store_writes::write_as_verb;
use heads::Ticket;
use supersede::{link_identical_titles, make_consistent};

/// What a rebuild changed and counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rebuilt {
    /// A line for each link or status it wrote into a ticket.
    pub changed: Vec<String>,
    pub active: usize,
    pub superseded: usize,
    pub archived: usize,
    pub regression_chains: usize,
    pub supersede_chains: usize,
    pub roadmap: String,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn text_error(path: &str) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |why| format!("{path}: {why}")
}

fn write(env: &Env, path: &str, text: &str) -> Result<(), String> {
    write_as_verb(env, path, text, Clock::system().now_ms).map_err(text_error(path))
}

/// Ids two files claim, in the order they appear.
fn shared_ids(tickets: &[Ticket]) -> Vec<&str> {
    let mut seen = std::collections::HashMap::new();
    for ticket in tickets {
        *seen.entry(ticket.id.as_str()).or_insert(0) += 1;
    }
    let mut shared: Vec<&str> = Vec::new();
    for ticket in tickets.iter().filter(|ticket| seen[ticket.id.as_str()] > 1) {
        if !shared.contains(&ticket.id.as_str()) {
            shared.push(&ticket.id);
        }
    }
    shared
}

/// Links tickets of one identical title, makes every supersede link hold on both sides, then writes the views. The
/// database is brought level with the store first, for the title check.
pub fn rebuild(env: &Env, kit_root: &str, root: &str) -> Result<Rebuilt, String> {
    let ai = join(&[root, ".ai"]);
    let folder = join(&[&ai, "tickets"]);
    let cache = cache_dir(env, kit_root);
    let mut changed = Vec::new();
    // Without a database no title is judged identical; the views need none.
    let _ = hydrate(env, kit_root, &Wanted { root: Some(root), ..Wanted::default() });
    changed.extend(link_identical_titles(env, &cache, &folder)?);
    changed.extend(make_consistent(env, &cache, &folder)?);

    let mut tickets = heads::tickets(&cache, &folder, false);
    tickets.extend(heads::tickets(&cache, &join(&[&folder, "archive"]), true));
    let shared = shared_ids(&tickets);
    if !shared.is_empty() {
        return Err(format!(
            "index-tickets: DUPLICATE ticket id(s): {}. Re-key one (scripts/next-id.mjs tickets) before regenerating.",
            shared.join(", ")
        ));
    }
    let write = |parts: &[&str], text: String| write(env, &join(parts), &text);
    let board = views::board(&tickets);
    write(&[&folder, "INDEX.md"], board.text)?;
    let (regressions, regression_chains) = views::regressions(&tickets);
    write(&[&ai, "REGRESSIONS.md"], regressions)?;
    let (superseded, supersede_chains) = views::superseded(&tickets);
    write(&[&ai, "SUPERSEDED.md"], superseded)?;
    let roadmap = match views::roadmap(&ai, &tickets) {
        Some((text, said)) => {
            write(&[&ai, "ROADMAP.md"], text)?;
            said
        }
        None => "ROADMAP.md left as-is (narrative mode)".to_string(),
    };
    if !changed.is_empty() {
        let _ = hydrate(env, kit_root, &Wanted { root: Some(root), ..Wanted::default() });
    }
    Ok(Rebuilt { changed, active: board.active, superseded: board.superseded, archived: board.archived, regression_chains, supersede_chains, roadmap })
}
