//! Whether anybody still wants a run that waits. An agent that ends its turn is resumed when the run ends, so its run keeps
//! its place in the queue. One that was stopped is not, and neither is anybody of a session that was closed: their runs
//! leave the queue. A stop by accident is mended within minutes, so a run stays for as long as that takes.

use std::fs;
use std::path::Path;

use kit_base::Env;
use kit_broker::lock::pid_alive;
use kit_store::subagent_transcript::{claude_home, last_activity_ms, stopped_by_harness, ClaudeDirs};
use serde_json::{json, Value};

use crate::record::join;

const LOOK_EVERY_MS: i64 = 30_000;
/// Agents stopped by accident went on after 370 s at the latest.
const RESUMED_WITHIN_MS: i64 = 600_000;

pub const AGENT_STOPPED: &str = "the kit, as its agent was stopped and not resumed";
pub const SESSION_CLOSED: &str = "the kit, as its session was closed";

pub struct Owner {
    dirs: ClaudeDirs,
    session: String,
    agent: Value,
    looked_ms: Option<i64>,
    /// When the session was last seen open; never for a harness that keeps no record of its sessions.
    open_ms: Option<i64>,
}

impl Owner {
    /// The owner a run names as `session|agent`.
    pub fn new(writer: &str, env: &Env) -> Owner {
        let (session, agent) = writer.split_once('|').unwrap_or((writer, ""));
        Owner { dirs: claude_home(env), session: session.to_string(), agent: json!({ "id": agent }), looked_ms: None, open_ms: None }
    }

    fn is_open(&self) -> bool {
        let Ok(entries) = fs::read_dir(join(&[&self.dirs.home, "sessions"])) else { return false };
        let is_it = |path: &Path| {
            match fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) {
                Some(record) => record["sessionId"] == self.session.as_str() && record["pid"].as_i64().is_some_and(pid_alive),
                // A torn record may be this session's; its file is named by the process.
                None => path.file_stem().and_then(|stem| stem.to_str()?.parse().ok()).is_some_and(pid_alive),
            }
        };
        entries.flatten().map(|entry| entry.path()).any(|path| path.extension().is_some_and(|end| end == "json") && is_it(&path))
    }

    /// Why nobody waits for the run any more. Reads the disk at most every `LOOK_EVERY_MS`.
    pub fn left(&mut self, now_ms: i64) -> Option<&'static str> {
        if self.session.is_empty() || self.looked_ms.is_some_and(|looked| now_ms - looked < LOOK_EVERY_MS) {
            return None;
        }
        self.looked_ms = Some(now_ms);
        if self.is_open() {
            self.open_ms = Some(now_ms);
        }
        if self.open_ms.is_some_and(|open| now_ms - open >= RESUMED_WITHIN_MS) {
            return Some(SESSION_CLOSED);
        }
        // The stop is the last thing its transcript holds.
        let is_quiet = last_activity_ms(&self.agent, &self.dirs).is_some_and(|last| now_ms as f64 - last >= RESUMED_WITHIN_MS as f64);
        (is_quiet && stopped_by_harness(&self.agent, &self.dirs)).then_some(AGENT_STOPPED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::now_ms;
    use crate::testing::Folder;

    const STOPPED: &str = "[Request interrupted by user for tool use]";
    const ENDED: &str = "My build is queued.";

    fn owner(home: &Folder) -> Owner {
        Owner::new("s1|a1", &Env::from_pairs([("CLAUDE_HOME", home.0.as_str())]))
    }

    fn says(home: &Folder, kind: &str, text: &str) {
        let dir = join(&[&home.0, "projects/p/s1/subagents"]);
        fs::create_dir_all(&dir).unwrap();
        fs::write(join(&[&dir, "agent-a1.jsonl"]), format!("{}\n", json!({ "type": kind, "message": { "content": [{ "type": "text", "text": text }] } }))).unwrap();
    }

    #[test]
    fn the_run_of_a_stopped_agent_leaves_once_nobody_resumed_it() {
        let home = Folder::new("stopped");
        says(&home, "user", STOPPED);
        let mut owner = owner(&home);
        let now = now_ms();
        assert_eq!(owner.left(now), None, "a stop by accident is mended by now");
        assert_eq!(owner.left(now + RESUMED_WITHIN_MS + LOOK_EVERY_MS), Some(AGENT_STOPPED));
        says(&home, "assistant", "It goes on.");
        assert_eq!(owner.left(now + 2 * (RESUMED_WITHIN_MS + LOOK_EVERY_MS)), None, "it was resumed");
    }

    #[test]
    fn the_run_of_an_agent_that_ended_its_turn_stays() {
        let home = Folder::new("ended");
        says(&home, "assistant", ENDED);
        assert_eq!(owner(&home).left(now_ms() + 10 * RESUMED_WITHIN_MS), None);
        assert_eq!(owner(&Folder::new("unknown")).left(now_ms()), None);
        assert_eq!(Owner::new("", &Env::from_pairs([("CLAUDE_HOME", home.0.as_str())])).left(now_ms()), None, "a person's own shell");
    }

    #[test]
    fn the_run_of_a_closed_session_leaves() {
        let home = Folder::new("closed");
        let dir = join(&[&home.0, "sessions"]);
        fs::create_dir_all(&dir).unwrap();
        let record = |pid: u32| fs::write(join(&[&dir, "1.json"]), json!({ "sessionId": "s1", "pid": pid }).to_string()).unwrap();
        record(std::process::id());
        let mut owner = owner(&home);
        let now = now_ms();
        assert_eq!(owner.left(now), None);
        record(u32::MAX - 3);
        assert_eq!(owner.left(now + LOOK_EVERY_MS), None, "it may be opened again");
        let torn = join(&[&dir, &format!("{}.json", std::process::id())]);
        fs::write(&torn, "{}}").unwrap();
        assert_eq!(owner.left(now + RESUMED_WITHIN_MS), None, "a record half written may be its own");
        fs::remove_file(&torn).unwrap();
        assert_eq!(owner.left(now + 2 * RESUMED_WITHIN_MS), Some(SESSION_CLOSED));
    }
}
