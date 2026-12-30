//! The captures that wait in `.ai/inbox`, and how one leaves it: a decision promotes it, or `t triage` makes a ticket of it
//! (scripts/t-triage.mjs, scripts/triage/write-item.mjs). A capture is never deleted, it moves to `inbox/triaged`.

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::local_files;
use kit_store::command::{file_error, Call};
use kit_store::store_writes::move_new_as_verb;

use crate::new::{write_ticket, Wish};
use crate::{cap_text, item_file, thrown, Done, Task};

pub const INBOX: &str = "inbox";
const NOTE: &str = ".md";
const README: &str = "readme";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn is_waiting(name: &str) -> bool {
    name.ends_with(NOTE) && !name.get(..README.len()).is_some_and(|start| start.eq_ignore_ascii_case(README))
}

/// The file names of the notes `wanted` names, each by its id or a start only one note has.
pub fn notes(root: &str, wanted: &[String]) -> Result<Vec<String>, String> {
    let folder = join(&[root, ".ai", INBOX]);
    let entries = local_files::entries(&folder).into_iter().flatten();
    let mut waiting: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| is_waiting(name)).collect();
    waiting.sort();
    let find = |name: &String| {
        let id = trim(name);
        let id = id.strip_suffix(NOTE).unwrap_or(id);
        let whole = format!("{id}{NOTE}");
        if waiting.contains(&whole) {
            return Ok(whole);
        }
        let starting: Vec<&str> = waiting.iter().map(String::as_str).filter(|name| name.starts_with(id)).collect();
        match starting[..] {
            [only] => Ok(only.to_string()),
            [] => Err(format!("no inbox note '{id}' in {folder}")),
            _ => Err(format!("inbox note '{id}' is ambiguous: {}", starting.join(", "))),
        }
    };
    wanted.iter().map(find).collect()
}

/// Moves a note out of the inbox and returns where it is now, from the store folder. Another note of its name stays.
pub fn to_triaged(call: &Call, ai: &str, file: &str) -> Result<String, String> {
    let (from, folder) = (join(&[ai, INBOX, file]), join(&[ai, INBOX, "triaged"]));
    std::fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
    let name = if local_files::exists(&from) {
        move_new_as_verb(&call.env, &from, &folder, file, call.now_ms).map_err(|why| file_error(&why, "rename", &from))?
    } else {
        file.to_string()
    };
    Ok(format!("{INBOX}/triaged/{name}"))
}

/// The capture a word names: a path, a file name in the inbox, or one without its ending.
fn capture(task: &Task, word: &str) -> Result<String, String> {
    let folder = join(&[&task.ai(), INBOX]);
    let places = [task.call.resolve(word), join(&[&folder, jspath::basename(Style::native(), word)]), join(&[&folder, &format!("{word}{NOTE}")])];
    let Some(path) = places.into_iter().find(|path| local_files::exists(path)) else {
        return Err(format!("t triage: no capture '{word}' (looked in {folder})"));
    };
    if jspath::basename(Style::native(), &jspath::dirname(Style::native(), &path)) != INBOX {
        return Err(format!("t triage: {path} is not directly in .ai/inbox/ (already triaged?)"));
    }
    Ok(path)
}

/// Makes a ticket of a capture, or with `--skip` only takes it out of the inbox; the line to print.
fn triaged(task: &mut Task, word: &str) -> Result<String, String> {
    if word.is_empty() {
        return Err("t triage: usage: t triage <inbox-file> [--type <type>] [--title \"<text>\"]".to_string());
    }
    let path = capture(task, word)?;
    let file = jspath::basename(Style::native(), &path);
    if task.flags.is_given("skip") {
        return Ok(format!("triage: skipped, capture moved to {}", to_triaged(task.call, &task.ai(), file)?));
    }
    let body = item_file::read(&path)?;
    let (own, text) = cap_text::kind_and_text(&body);
    let kind = task.flags.text("type").unwrap_or(own);
    if kind.is_empty() {
        return Err("t triage: the capture carries no (type) tag; pass --type <ticket type>".to_string());
    }
    let title = task.flags.text("title").map_or_else(|| cap_text::title(text), str::to_string);
    let wish = Wish { kind, title: trim(&title), description: text, priority: task.flags.text("priority"), ..Wish::default() };
    let (id, path) = write_ticket(task.call, &task.root, &wish)?;
    let ticket = task.relative(&path);
    let moved = to_triaged(task.call, &task.ai(), file).map_err(|why| {
        task.refresh();
        format!("t triage: the ticket {id} is written ({ticket}), but its capture is still in the inbox ({why}). Do not triage it again; run: t triage {file} --skip")
    })?;
    Ok(format!("triage: {id} -> {ticket} (capture moved to {moved})"))
}

pub fn triage(task: &mut Task) -> Done {
    let word = task.word(0).to_string();
    let line = triaged(task, &word).map_err(thrown)?;
    task.refresh();
    task.say(line);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_named_by_its_id_or_by_a_start_no_other_has() {
        let root = std::env::temp_dir().join(format!("kit-t-inbox-{}", std::process::id()));
        let inbox = root.join(".ai").join(INBOX);
        std::fs::create_dir_all(&inbox).unwrap();
        for name in ["2026-01-01-1000.md", "2026-01-01-1000-a.md", "2026-01-02-b.md", "README.md"] {
            std::fs::write(inbox.join(name), "x").unwrap();
        }
        let named = |id: &str| notes(&root.to_string_lossy(), &[id.to_string()]);
        assert_eq!(named(" 2026-01-01-1000 "), Ok(vec!["2026-01-01-1000.md".to_string()]));
        assert_eq!(named("2026-01-02"), Ok(vec!["2026-01-02-b.md".to_string()]));
        assert!(named("2026-01-01").is_err_and(|why| why.ends_with("ambiguous: 2026-01-01-1000-a.md, 2026-01-01-1000.md")));
        assert!(named("README").is_err_and(|why| why.starts_with("no inbox note 'README' in ")));
        let env = kit_base::Env::from_pairs([("CLAUDE_KIT_TURN_STATE", root.join("turns").to_string_lossy().as_ref())]);
        let call = Call::new(Vec::new(), String::new(), env, String::new(), 0);
        let triaged = || to_triaged(&call, &root.join(".ai").to_string_lossy(), "2026-01-02-b.md");
        assert_eq!(triaged(), Ok("inbox/triaged/2026-01-02-b.md".to_string()));
        std::fs::write(inbox.join("2026-01-02-b.md"), "another").unwrap();
        assert_eq!(triaged(), Ok("inbox/triaged/2026-01-02-b-2.md".to_string()));
        let text = |name: &str| std::fs::read_to_string(inbox.join("triaged").join(name)).unwrap();
        assert_eq!((text("2026-01-02-b.md").as_str(), text("2026-01-02-b-2.md").as_str()), ("x", "another"));
        assert!(!inbox.join("2026-01-02-b.md").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
