//! A ticket's Notes (the reader half of scripts/broker/red-run.mjs). Counting red runs and refusing a submit belong
//! to the daemon and stay JavaScript.

use kit_base::Env;
use kit_store::cache::{project_items, Query};

fn notes_of(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let Some(at) = text.find("\n## Notes") else { return String::new() };
    let rest = &text[at + 1..];
    match rest.get(1..).and_then(|after| after.find("\n## ")) {
        Some(next) => rest[..next + 1].to_string(),
        None => rest.to_string(),
    }
}

/// The ticket's `## Notes` section, its file found through the work-item database, a live ticket before an archived
/// one; `Ok(None)` when there is none. An `Err` is a database that cannot answer or a file it names that will not read.
pub fn ticket_notes(env: &Env, root: &str, ticket: &str) -> Result<Option<String>, String> {
    env.once("ticket-notes", &format!("{root}\0{ticket}"), |env| read_notes(env, root, ticket))
}

fn read_notes(env: &Env, root: &str, ticket: &str) -> Result<Option<String>, String> {
    let query = Query { stores: &["tickets"], ids: &[ticket], ..Query::default() };
    let mut found = project_items(env, root, query).map_err(|why| why.to_string())?;
    // `tickets/<name>` is live, `tickets/archive/<name>` is not.
    found.sort_by_key(|(item, _)| item.file.matches('/').count());
    for (_, file) in &found {
        match std::fs::read(file) {
            Ok(bytes) => return Ok(Some(notes_of(&String::from_utf8_lossy(&bytes)))),
            // Moved since the database was filled.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{file}: {error}")),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use kit_store::cache::testing::hydrated;

    #[test]
    fn notes_end_at_the_next_section() {
        let dir = Scratch::new("notes");
        dir.write(".ai/config.yml", "ids:\n  key: \"T\"\n");
        dir.write(".ai/tickets/T-T001-a.md", "---\nid: T-T001\n---\r\n\r\n## Notes\r\none\r\n\r\n## History\r\nx\r\n");
        dir.write(".ai/tickets/archive/T-T002-b.md", "---\nid: T-T002\n---\n## Plan\n\n## Notes\nlast\n");
        dir.write(".ai/tickets/T-T003-c.md", "---\nid: T-T003\n---\n## Plan\n");
        let env = hydrated(&dir.root());
        let notes = |id: &str| ticket_notes(&env, &dir.root(), id).expect("read");
        assert_eq!(notes("T-T001").as_deref(), Some("## Notes\none\n"));
        assert_eq!(notes("T-T002").as_deref(), Some("## Notes\nlast\n"));
        assert_eq!(notes("T-T003").as_deref(), Some(""));
        assert_eq!(notes("T-T004"), None);
    }
}
