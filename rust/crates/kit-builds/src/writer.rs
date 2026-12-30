//! Who sends a `builds` call that starts, ends or waits for something. The build-wrap check keeps one note for each call it
//! sees, which names the writer of a call typed without the export.

use kit_base::runtime_path::runtime_root;
use kit_base::Env;
use kit_store::subagent_transcript::{claude_home, has_session, in_session};
use kit_store::writer_env::WRITER_ENV;
use regex::Regex;
use serde_json::{json, Value};

use crate::record::join;

const FOLDER: &str = "writer-notes";
const UNUSED: &str = ".json";
const USED: &str = ".used";
const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";

struct Note {
    file: String,
    writer: String,
    command: String,
    is_used: bool,
}

impl Note {
    fn session(&self) -> &str {
        session_of(&self.writer)
    }
}

pub fn session_of(writer: &str) -> &str {
    writer.split('|').next().unwrap_or("")
}

fn notes(env: &Env) -> Vec<Note> {
    let dir = join(&[&runtime_root(env), FOLDER]);
    let mut names: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let read = |name: String| {
        let file = join(&[&dir, &name]);
        let note: Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
        let text = |key: &str| note.get(key).and_then(Value::as_str).map(str::to_string);
        Some(Note { writer: text("writer")?, command: text("command")?, is_used: !name.ends_with(UNUSED), file })
    };
    names.into_iter().filter_map(read).collect()
}

/// Whether `command` hands `flag` exactly `value`: quoted, or as one bare word.
fn sends(command: &str, flag: &str, value: &str) -> bool {
    let value = regex::escape(value);
    let form = format!(r#"{flag}(?:\s+|=)(?:"{value}"|'{value}'|{value}(?:[\s;&|)]|$))"#);
    Regex::new(&form).is_ok_and(|form| form.is_match(command))
}

fn is_agents_shell(env: &Env) -> bool {
    env.non_empty("CLAUDECODE").is_some() || env.non_empty(SESSION_ENV).is_some()
}

/// The writer of the call that hands `flag` the word `value`, "" outside an agent's shell and where none of its calls was
/// noted, or why it cannot be named.
pub fn named(flag: &str, value: &str, env: &Env) -> Result<String, String> {
    if let Some(writer) = env.non_empty(WRITER_ENV) {
        return Ok(writer.to_string());
    }
    if !is_agents_shell(env) {
        return Ok(String::new());
    }
    let refused = |why: &str| Err(format!("builds {flag}: {why}, so no writer can be named. Resend with the `export CLAUDE_KIT_BUILD_WRITER=…` line of your start notice in front (KIT-D232)."));
    let notes = notes(env);
    let session = env.get(SESSION_ENV).unwrap_or("");
    let matching: Vec<&Note> = notes.iter().filter(|note| !note.is_used && sends(&note.command, flag, value)).collect();
    let mine: Vec<&&Note> = matching.iter().filter(|note| note.session() == session).collect();
    let Some(first) = mine.first() else {
        let is_noted = !matching.is_empty() || notes.iter().any(|note| note.session() == session);
        return if is_noted { refused("no note of this call matches what builds was given") } else { Ok(String::new()) };
    };
    if mine.iter().any(|note| note.writer != first.writer) {
        return refused("two writers sent this same call");
    }
    // Kept as used: a second run of this call must not pass for a run nobody noted.
    match std::fs::rename(&first.file, format!("{}{USED}", first.file)) {
        Ok(()) => Ok(first.writer.clone()),
        Err(_) => refused("its note was taken by another run"),
    }
}

/// Why `writer` is refused: no transcript shows it. Outside an agent's shell any name stands.
pub fn unknown(writer: &str, env: &Env) -> Option<String> {
    if writer.is_empty() || !is_agents_shell(env) {
        return None;
    }
    let dirs = claude_home(env);
    let plain = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    let is_known = match writer.split('|').collect::<Vec<_>>()[..] {
        [session, ""] if plain(session) => has_session(session, &dirs),
        [session, agent] if plain(session) && plain(agent) => in_session(&json!({ "id": agent }), session, &dirs),
        _ => false,
    };
    (!is_known).then(|| format!("builds --wait: \"{writer}\" is not a known writer (no transcript of that session and agent), so no hold is opened for it. Resend without --writer, with the `export CLAUDE_KIT_BUILD_WRITER=…` line of your start notice in front (KIT-T2431)."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_note_names_the_writer_of_one_call_once() {
        let folder = Folder::new("notes");
        let env = Env::from_pairs([("CLAUDE_KIT_RUNTIME", folder.0.as_str()), (SESSION_ENV, "s1")]);
        assert_eq!(named("--run", "cargo test", &env), Ok(String::new()), "nothing was noted");
        let dir = join(&[&folder.0, FOLDER]);
        std::fs::create_dir_all(&dir).unwrap();
        let note = |name: &str, writer: &str, command: &str| std::fs::write(join(&[&dir, name]), json!({ "writer": writer, "command": command }).to_string()).unwrap();
        note("1-s1-a1.json", "s1|a1", "builds --run \"cargo test\" --out target/x.txt");
        assert_eq!(named("--run", "cargo test", &env), Ok("s1|a1".to_string()));
        assert!(named("--run", "cargo test", &env).unwrap_err().contains("no note of this call"), "its note is used");
        note("2-s1-a1.json", "s1|a1", "builds --run 'cargo test'");
        note("3-s1-a2.json", "s1|a2", "builds --run=\"cargo test\"");
        assert!(named("--run", "cargo test", &env).unwrap_err().contains("two writers"));
        let exported = Env::from_pairs([(WRITER_ENV, "s9|a9")]);
        assert_eq!(named("--run", "x", &exported), Ok("s9|a9".to_string()));
        assert_eq!(named("--run", "x", &Env::from_pairs([])), Ok(String::new()));
    }

    #[test]
    fn only_a_writer_with_a_transcript_is_known() {
        let folder = Folder::new("known");
        std::fs::create_dir_all(join(&[&folder.0, "projects/p/s1/subagents"])).unwrap();
        std::fs::write(join(&[&folder.0, "projects/p/s1/subagents/agent-a1.jsonl"]), "").unwrap();
        let env = Env::from_pairs([("CLAUDE_HOME", folder.0.as_str()), (SESSION_ENV, "s1")]);
        assert_eq!(["s1|a1", "s1|", ""].map(|writer| unknown(writer, &env)), [None, None, None]);
        assert!(["s1", "s1|a2", "s2|", "s1|a1|x", "../s1|"].iter().all(|writer| unknown(writer, &env).is_some()));
    }
}
