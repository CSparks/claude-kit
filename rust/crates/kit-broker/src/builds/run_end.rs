//! Who settles that a run ends before its command does: one note beside the run's record, which only its first maker gets to
//! write. Either somebody asks the run to end, or the command says that it is at a step nothing may cut off. A command that
//! gets [`commit`] is not stopped until it lets go; one that was asked to end first is refused and must not take the step.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Result as Written, Write};
use std::thread;
use std::time::Duration;

use kit_base::Env;
use serde_json::Value;

use crate::lock::pid_alive;

/// Names the note to the command of a run.
pub const NOTE_ENV: &str = "CLAUDE_KIT_RUN_CANCEL_FILE";
const ENDING: &str = ".cancel";
/// Before the number of the process that is at such a step. No writer's name begins so.
const COMMITTED: &str = "committed ";
const READS: usize = 5;
const READ_AGAIN_AFTER: Duration = Duration::from_millis(100);

#[derive(Debug, PartialEq, Eq)]
pub enum Note {
    /// Who asked the run to end.
    End(String),
    /// The process at a step that nothing may cut off.
    Committed(i64),
    /// Made and not written yet.
    Unwritten,
}

pub fn note_path(record_path: &str) -> String {
    format!("{record_path}{ENDING}")
}

fn read(note: &str) -> Option<Note> {
    let text = fs::read_to_string(note).ok()?;
    let text = text.trim();
    Some(match text.strip_prefix(COMMITTED) {
        _ if text.is_empty() => Note::Unwritten,
        Some(pid) => Note::Committed(pid.parse().unwrap_or(0)),
        None => Note::End(text.to_string()),
    })
}

fn put(note: &str, text: &str) -> Written<()> {
    OpenOptions::new().write(true).create_new(true).open(note)?.write_all(text.as_bytes())
}

/// Who asked the run at `record_path` to end.
pub fn asked_by(record_path: &str) -> Option<String> {
    match read(&note_path(record_path)) {
        Some(Note::End(who)) => Some(who),
        _ => None,
    }
}

/// Asks the run to end; whether it will, which is not so while its command is at a step that nothing may cut off.
pub fn ask_to_end(record_path: &str, who: &str) -> Written<bool> {
    let note = note_path(record_path);
    match put(&note, who) {
        Ok(()) => return Ok(true),
        Err(why) if why.kind() != ErrorKind::AlreadyExists => return Err(why),
        Err(_) => {}
    }
    match read(&note) {
        Some(Note::End(_)) => Ok(true),
        // No command takes over what a dead one left, so nobody else writes here.
        Some(Note::Committed(pid)) if !pid_alive(pid) => fs::write(&note, who).map(|()| true),
        _ => Ok(false),
    }
}

/// The step, while it is held.
#[derive(Debug)]
pub struct Committed(Option<String>);

impl Drop for Committed {
    fn drop(&mut self) {
        if let Some(note) = &self.0 {
            let _ = fs::remove_file(note);
        }
    }
}

fn is_running(record_path: &str) -> bool {
    for _ in 0..READS {
        if let Some(record) = fs::read(record_path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) {
            return record["status"] == "running";
        }
        thread::sleep(READ_AGAIN_AFTER);
    }
    false
}

/// Refuses once the run this command belongs to was asked to end.
pub fn still_wanted(env: &Env) -> Result<(), String> {
    match env.non_empty(NOTE_ENV).and_then(read) {
        Some(Note::End(who)) => Err(format!("the run was asked to end by {who}")),
        _ => Ok(()),
    }
}

/// Takes the step for the command of a run; without a run nobody else can end it that way and it is given at once.
pub fn commit(env: &Env) -> Result<Committed, String> {
    let Some(note) = env.non_empty(NOTE_ENV) else { return Ok(Committed(None)) };
    if let Err(why) = put(note, &format!("{COMMITTED}{}", std::process::id())) {
        still_wanted(env)?;
        return Err(format!("the run's note {note} cannot be taken: {why}"));
    }
    let held = Committed(Some(note.to_string()));
    if note.strip_suffix(ENDING).is_some_and(is_running) { Ok(held) } else { Err("the run it belongs to has ended".to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Run(std::path::PathBuf);

    impl Run {
        fn new(name: &str) -> Run {
            let dir = std::env::temp_dir().join(format!("kit-run-end-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("run.json"), r#"{"status":"running"}"#).unwrap();
            Run(dir)
        }

        fn record(&self) -> String {
            self.0.join("run.json").to_string_lossy().into_owned()
        }

        fn env(&self) -> Env {
            let mut env = Env::default();
            env.set(NOTE_ENV, &note_path(&self.record()));
            env
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_first_of_the_two_settles_it() {
        let run = Run::new("first");
        let (record, env) = (run.record(), run.env());
        let held = commit(&env).unwrap();
        assert!(!ask_to_end(&record, "s1|a1").unwrap() && asked_by(&record).is_none() && still_wanted(&env).is_ok());
        drop(held);
        assert!(ask_to_end(&record, "s1|a1").unwrap() && ask_to_end(&record, "s1|a2").unwrap());
        assert_eq!(asked_by(&record).as_deref(), Some("s1|a1"));
        assert_eq!(commit(&env).unwrap_err(), "the run was asked to end by s1|a1");
        assert_eq!(asked_by(&record).as_deref(), Some("s1|a1"), "a refused command leaves the note");
    }

    #[test]
    fn of_two_at_once_exactly_one_gets_it() {
        const ROUNDS: usize = 200;
        let run = Run::new("race");
        let (record, env) = (run.record(), run.env());
        for round in 0..ROUNDS {
            let (will_end, is_committed) = thread::scope(|scope| {
                let step = scope.spawn(|| commit(&env));
                let will_end = ask_to_end(&record, "s1|a1").unwrap();
                // Held until both are through, as a command holds it over its step.
                let step = step.join().unwrap();
                (will_end, step.is_ok())
            });
            assert!(will_end != is_committed, "round {round}: ends {will_end}, committed {is_committed}");
            let _ = fs::remove_file(note_path(&record));
        }
    }

    #[test]
    fn a_step_is_not_given_after_the_run_and_a_dead_one_holds_nothing() {
        const NO_PROCESS: u32 = 2_147_483_646;
        let run = Run::new("after");
        let (record, env) = (run.record(), run.env());
        fs::write(&record, r#"{"status":"cancelled"}"#).unwrap();
        assert_eq!(commit(&env).unwrap_err(), "the run it belongs to has ended");
        assert!(!fs::exists(note_path(&record)).unwrap());
        fs::write(note_path(&record), format!("{COMMITTED}{NO_PROCESS}")).unwrap();
        assert!(ask_to_end(&record, "s1|a1").unwrap());
        assert_eq!(asked_by(&record).as_deref(), Some("s1|a1"));
        assert!(commit(&Env::default()).is_ok(), "a command of no run");
    }
}
