//! Which program is at the other end of a connection of this machine, read from the system itself ([`super::program`]): nothing
//! the program says of itself counts. An event is taken from Claude Code as it was recorded when it started `kit-hook door`:
//! that very process, or another run of the same file.
//!
//! This keeps out another user's program, a stray program or a web page of this machine, and whoever guesses. A program of the
//! same user can rewrite the hook lines themselves, so nothing here is meant to stop it.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

pub use super::program::holder;
use super::program::{self as of_system, Program};
use crate::files::{read_object, replace};
use crate::lease::Place;

/// How the name of Claude Code's own program starts, also after an update has renamed the running one.
const CLAUDE_CODE: &str = "claude";
/// The folder of Claude Code's own installer, where the name of the program is its version.
const VERSIONS: &str = "claude/versions";
/// The name of the program that has the door.
const DOOR: &str = "hook-service";
const KEPT_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);

impl Program {
    fn name(&self) -> String {
        Path::new(&self.path).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
    }

    pub fn is_a_door(&self) -> bool {
        self.is_of_this_user && self.name() == DOOR
    }

    fn is_claude_code(&self) -> bool {
        self.name().starts_with(CLAUDE_CODE) || Path::new(&self.path).parent().is_some_and(|folder| folder.ends_with(VERSIONS))
    }

    fn record(&self) -> Value {
        json!({ "pid": self.pid, "started": self.started.to_string(), "path": self.path })
    }

    fn is_recorded(&self, records: &[Value]) -> bool {
        let own = self.record();
        records.iter().any(|record| record["pid"] == own["pid"] && record["started"] == own["started"] || record["path"] == own["path"])
    }
}

/// Lets the program `pid` of this user send events.
pub fn record(place: &Place, pid: u32) -> io::Result<()> {
    let program = of_system::program(pid).filter(|program| program.is_of_this_user).ok_or_else(|| io::Error::other("the system does not say that this user runs it"))?;
    let file = format!("{}/{pid}.json", place.callers());
    if read_object(&file).as_ref() == Some(&program.record()) {
        return Ok(());
    }
    place.create()?;
    fs::create_dir_all(place.callers())?;
    for old in fs::read_dir(place.callers())?.flatten() {
        let made = old.metadata().and_then(|meta| meta.modified()).ok();
        if made.and_then(|made| SystemTime::now().duration_since(made).ok()).is_some_and(|age| age > KEPT_FOR) {
            let _ = fs::remove_file(old.path());
        }
    }
    replace(&file, &program.record())
}

/// Records the Claude Code that started this program.
pub fn record_parent(place: &Place) -> Result<(), String> {
    let parent = of_system::parent().ok_or("the system does not say which program started this one, and the door takes events of Claude Code alone")?;
    if !parent.is_claude_code() {
        return Err(format!("this session is run by {}, and the door takes events of Claude Code's own program alone", parent.path));
    }
    record(place, parent.pid).map_err(|error| error.to_string())
}

fn judged(program: Option<Program>, records: &[Value]) -> Result<(), String> {
    let Some(program) = program else { return Err("refused: the system does not say which program asks".into()) };
    if !program.is_of_this_user {
        return Err(format!("refused: {} runs as another user", program.path));
    }
    if program.is_recorded(records) {
        return Ok(());
    }
    Err(format!("refused: {} is not the Claude Code that started these checks. A session that began before them is known from its next prompt on", program.path))
}

/// Whether the program that connected from the port `from` to the port `to` may send events.
pub fn may_send(place: &Place, from: u16, to: u16) -> Result<(), String> {
    let entries = fs::read_dir(place.callers()).into_iter().flatten().flatten();
    let records: Vec<Value> = entries.filter_map(|entry| read_object(&entry.path().to_string_lossy())).collect();
    judged(of_system::caller(from, to), &records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(pid: u32, started: u64, path: &str, is_of_this_user: bool) -> Program {
        Program { pid, started, path: path.into(), is_of_this_user }
    }

    #[test]
    fn only_the_recorded_program_of_this_user_may_send() {
        let recorded = [program(7, 100, "/home/ann/bin/claude", true).record()];
        let asked = |program: Option<Program>| judged(program, &recorded);
        assert_eq!(asked(Some(program(7, 100, "/home/ann/bin/claude", true))), Ok(()));
        assert_eq!(asked(Some(program(7, 100, "/home/ann/bin/claude.old", true))), Ok(()), "an update renamed the running program");
        assert_eq!(asked(Some(program(9, 300, "/home/ann/bin/claude", true))), Ok(()), "another session of the same program");
        for (program, why) in [
            (Some(program(7, 100, "/home/ann/bin/claude", false)), "another user"),
            (Some(program(8, 100, "/tmp/claude", true)), "is not the Claude Code"),
            (Some(program(7, 200, "/usr/bin/curl", true)), "is not the Claude Code"),
            (None, "does not say"),
        ] {
            assert!(asked(program).unwrap_err().contains(why), "{why}");
        }
    }

    #[test]
    fn claude_code_is_known_by_its_name_or_by_the_folder_of_its_versions() {
        for (path, is_it) in [
            ("/home/ann/.local/bin/claude", true),
            ("/home/ann/.local/bin/Claude.exe", true),
            ("/home/ann/.local/share/claude/versions/2.1.355", true),
            ("/home/ann/.local/share/claude/versions/2.1.355/bin/node", false),
            ("/usr/bin/node", false),
            ("/usr/bin/bash", false),
            ("/home/ann/other-claude/versions/3", false),
        ] {
            assert_eq!(program(7, 100, path, true).is_claude_code(), is_it, "{path}");
        }
    }
}
