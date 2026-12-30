//! `kit-hook loaded`, a line at the start of a session: says loudly when the in-process hooks module did not load, for then no
//! check of the kit runs at all. The module leaves `<service folder>/loaded/<session id>` at every start of a session; the file
//! is removed here, so each start needs its own. The wiring of the door has no module and needs no such line.

use std::fs;
use std::io;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use crate::lease::Place;

pub const LOADED: &str = "loaded";
const LOOK_EVERY: Duration = Duration::from_millis(50);
const GATES_OFF: &str = "KIT GATES OFF: the kit's in-process hooks module did not load in this session, so no kit hook runs: no tool call, commit or questionnaire is checked, no agent is briefed, and the end of a turn passes no gate. Start a new session; if it repeats, report it as a kit bug.";

pub struct Timing {
    pub wait: Duration,
    /// An older sign is of an earlier start. The module may wait for the service in between, 15 minutes at most (client.js).
    pub fresh: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing { wait: Duration::from_secs(5), fresh: Duration::from_secs(16 * 60) }
    }
}

/// None when the file is not there.
fn age_of(file: &str) -> Option<Duration> {
    let made = fs::metadata(file).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(made).unwrap_or_default())
}

fn remove(path: &str) {
    let _ = if fs::metadata(path).is_ok_and(|meta| meta.is_dir()) { fs::remove_dir_all(path) } else { fs::remove_file(path) };
}

fn appears(file: &str, timing: &Timing) -> bool {
    let started = Instant::now();
    loop {
        if age_of(file).is_some_and(|age| age < timing.fresh) {
            return true;
        }
        if started.elapsed() >= timing.wait {
            return false;
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// What the line prints for the payload `raw`, nothing when the module of the session loaded.
pub fn answer(raw: &str, place: &Place, timing: &Timing) -> io::Result<String> {
    let payload: Value = serde_json::from_str(raw)?;
    let session = payload["session_id"].as_str().unwrap_or("");
    let dir = place.loaded();
    place.create()?;
    fs::create_dir_all(&dir)?;
    let is_name = !session.is_empty() && session.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte));
    let sign = format!("{dir}/{session}");
    let is_loaded = is_name && appears(&sign, timing);
    if is_loaded {
        remove(&sign);
    }
    for entry in fs::read_dir(&dir)?.flatten() {
        let path = entry.path().to_string_lossy().into_owned();
        if age_of(&path).is_some_and(|age| age > timing.fresh) {
            remove(&path);
        }
    }
    if is_loaded {
        return Ok(String::new());
    }
    let context = format!("{GATES_OFF} Tell the maintainer before any other work.");
    Ok(json!({ "systemMessage": GATES_OFF, "hookSpecificOutput": { "hookEventName": "SessionStart", "additionalContext": context } }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lease::DIR_ENV;
    use hook_core::testing::TempDir;
    use kit_base::Env;

    const AT_ONCE: Timing = Timing { wait: Duration::ZERO, fresh: Duration::from_secs(60) };

    fn asked(dir: &TempDir, session: &str, timing: &Timing) -> String {
        let place = Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]));
        answer(&json!({ "hook_event_name": "SessionStart", "session_id": session }).to_string(), &place, timing).unwrap()
    }

    #[test]
    fn a_session_whose_module_did_not_load_is_told_its_gates_are_off() {
        let dir = TempDir::new("loaded");
        for session in ["gone", "", "../service"] {
            let said: Value = serde_json::from_str(&asked(&dir, session, &AT_ONCE)).unwrap();
            assert!(said["systemMessage"].as_str().unwrap().starts_with("KIT GATES OFF"), "{session}");
            assert!(said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("no kit hook runs"));
        }
    }

    #[test]
    fn a_session_whose_module_loaded_is_told_nothing_and_a_later_start_needs_a_sign_of_its_own() {
        let dir = TempDir::new("loaded");
        dir.write("service/loaded/here", "");
        dir.write("service/loaded/other", "");
        assert_eq!(asked(&dir, "here", &AT_ONCE), "");
        assert!(!asked(&dir, "here", &AT_ONCE).is_empty(), "the sign was used up");
        assert_eq!(asked(&dir, "other", &AT_ONCE), "", "that of another session stays");
    }

    #[test]
    fn a_sign_that_comes_while_it_waits_counts_and_an_old_one_does_not() {
        let dir = TempDir::new("loaded");
        dir.write("service/loaded/old", "");
        thread::sleep(Duration::from_millis(30));
        assert!(!asked(&dir, "old", &Timing { wait: Duration::ZERO, fresh: Duration::from_millis(1) }).is_empty());
        assert!(!fs::exists(dir.path("service/loaded/old")).unwrap(), "one of an earlier start is cleared away");
        let late = thread::scope(|scope| {
            let waits = scope.spawn(|| asked(&dir, "late", &Timing { wait: Duration::from_secs(20), ..AT_ONCE }));
            thread::sleep(Duration::from_millis(200));
            dir.write("service/loaded/late", "");
            waits.join().unwrap()
        });
        assert_eq!(late, "");
    }

    #[test]
    fn a_file_in_the_place_of_the_folder_is_no_sign() {
        let dir = TempDir::new("loaded");
        dir.write("service/loaded", "");
        assert!(!asked(&dir, "here", &AT_ONCE).is_empty());
        assert!(fs::metadata(dir.path("service/loaded")).unwrap().is_dir());
    }
}
