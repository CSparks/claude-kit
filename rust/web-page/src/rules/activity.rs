//! A ticket's history and its comments as one stream, oldest first.

use crate::server::types::{Comment, Event};

pub enum Entry {
    Event(Event),
    Comment(Comment),
}

impl Entry {
    fn stamp(&self) -> &str {
        match self {
            Entry::Event(event) => event.ts.trim(),
            Entry::Comment(comment) => comment.ts.trim(),
        }
    }
}

/// The history holds a cut copy of each comment, which is left out.
pub fn merged(history: Vec<Event>, comments: Vec<Comment>) -> Vec<Entry> {
    let events = history.into_iter().filter(|event| event.event != "comment").map(Entry::Event);
    let mut entries: Vec<Entry> = events.chain(comments.into_iter().map(Entry::Comment)).collect();
    entries.sort_by(|a, b| a.stamp().cmp(b.stamp()));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_stands_once_at_its_time() {
        let event = |ts: &str, event: &str| Event { ts: ts.into(), event: event.into(), detail: String::new() };
        let comment = Comment { ordinal: 1, ts: "2026-01-02 09:00".into(), author: "a".into(), text: "x".into(), unread: false };
        let entries = merged(vec![event("2026-01-01T10:00", "created"), event("2026-01-02T09:00", "comment"), event("2026-01-03T10:00", "status")], vec![comment]);
        let names: Vec<&str> = entries.iter().map(|entry| if let Entry::Event(event) = entry { event.event.as_str() } else { "said" }).collect();
        assert_eq!(names, ["created", "said", "status"]);
    }
}
