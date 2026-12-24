//! A ticket's Notes (the reader half of scripts/broker/red-run.mjs). Counting red runs and refusing a submit belong
//! to the daemon and stay JavaScript.

use std::path::Path;

use kit_base::jspath::{self, Style};

fn notes_of(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let Some(at) = text.find("\n## Notes") else { return String::new() };
    let rest = &text[at + 1..];
    match rest.get(1..).and_then(|after| after.find("\n## ")) {
        Some(next) => rest[..next + 1].to_string(),
        None => rest.to_string(),
    }
}

/// The ticket's `## Notes` section; `Ok(None)` when its file is not found.
pub fn ticket_notes(root: &str, ticket: &str) -> Result<Option<String>, String> {
    let style = Style::native();
    let tickets = jspath::join(style, &[root, ".ai", "tickets"]);
    let prefix = format!("{ticket}-");
    for dir in [tickets.clone(), jspath::join(style, &[&tickets, "archive"])] {
        if !Path::new(&dir).exists() {
            continue;
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|error| format!("{dir}: {error}"))?
            .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
            .collect();
        names.sort();
        let Some(name) = names.iter().find(|f| f.starts_with(&prefix) && f.ends_with(".md")) else { continue };
        let file = jspath::join(style, &[&dir, name]);
        let bytes = std::fs::read(&file).map_err(|error| format!("{file}: {error}"))?;
        return Ok(Some(notes_of(&String::from_utf8_lossy(&bytes))));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn notes_end_at_the_next_section() {
        let dir = Scratch::new("notes");
        dir.write(".ai/tickets/T-1-a.md", "# t\r\n\r\n## Notes\r\none\r\n\r\n## History\r\nx\r\n");
        dir.write(".ai/tickets/archive/T-2-b.md", "## Plan\n\n## Notes\nlast\n");
        dir.write(".ai/tickets/T-3-c.md", "## Plan\n");
        let notes = |id: &str| ticket_notes(&dir.root(), id).expect("read");
        assert_eq!(notes("T-1").as_deref(), Some("## Notes\none\n"));
        assert_eq!(notes("T-2").as_deref(), Some("## Notes\nlast\n"));
        assert_eq!(notes("T-3").as_deref(), Some(""));
        assert_eq!(notes("T-4"), None);
    }
}
