//! What the status line keeps of a session from one drawing to the next: the time it spent on answers of the API.

use std::fs;
use std::time::Duration;

use kit_base::served_mark::{age, is_id};
use serde_json::Value;

use crate::join;

const DIR: &str = "usage-seen";
const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub struct Session {
    pub id: String,
    /// The file of the session.
    pub file: String,
    /// It had an answer since its last status line. The first line of a session tells nothing.
    pub was_heard: bool,
}

fn drop_old(dir: &str) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if age(&entry.path().to_string_lossy()).is_some_and(|age| age > KEPT) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl Session {
    /// Notes the session's API time; `None` for an input without one or without a session.
    pub fn note(input: &Value, home: &str) -> Option<Session> {
        let id = input["session_id"].as_str().filter(|id| is_id(id))?;
        let spent = input["cost"]["total_api_duration_ms"].as_f64()?;
        let dir = join(&[home, DIR]);
        let file = join(&[&dir, id]);
        let before = fs::read_to_string(&file).unwrap_or_default();
        let now = spent.to_string();
        if before != now {
            fs::create_dir_all(&dir).ok()?;
            if before.is_empty() {
                drop_old(&dir);
            }
            fs::write(&file, &now).ok()?;
        }
        Some(Session { id: id.to_string(), file, was_heard: !before.is_empty() && before != now && spent > 0.0 })
    }
}
