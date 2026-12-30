//! The anchor line of a decision: its id and title go onto `.ai/SESSION.md` with it (KIT-T1139, KIT-T2541).

use kit_base::jspath::{self, Style};
use kit_base::{local_files, Env};

use super::{dated_line, edit_session, join, text_of, write_session, Edit, WriteOptions};
use crate::js::date_parse;

const REVISION_WINDOW_MS: i64 = 60 * 60 * 1000;
pub const DECIDED: &str = "decided";
/// The line of the same decision revised within the hour is rewritten.
pub const REVISED: &str = "revised";

fn recent_revision(root: &str, id: &str, now_ms: i64) -> Result<Option<String>, String> {
    let path = join(&[root, ".ai", "SESSION.md"]);
    if !local_files::exists(&path) {
        return Ok(None);
    }
    let mark = format!("] {REVISED} {id}: ");
    let is_recent = |line: &&str| {
        let at = line.strip_prefix("- [").and_then(|rest| rest.split_once(&mark)).and_then(|(at, _)| date_parse(at, 0));
        at.is_some_and(|at| now_ms - at < REVISION_WINDOW_MS)
    };
    let text = text_of(&path)?;
    let held = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).find(is_recent);
    Ok(held.map(str::to_string))
}

/// Notes the decision and returns the line to print.
pub fn note_decision(root: &str, verb: &str, id: &str, title: &str, now_ms: i64, env: &Env) -> Result<String, String> {
    let text = format!("{verb} {id}: {title}");
    let held = if verb == REVISED { recent_revision(root, id, now_ms)? } else { None };
    let (how, backup) = match held {
        Some(old) => ("line rewritten", edit_session(root, &Edit::Fix { old: &old, new: &dated_line(&text, now_ms) }, true, now_ms, env)?.backup),
        None => {
            let options = WriteOptions { append: false, replace: false, from_file: false, now_ms, backup: true };
            ("noted", write_session(root, &text, &options, env)?.backup)
        }
    };
    let kept = backup.map_or_else(String::new, |file| format!("; previous kept at {}", jspath::slashed(&jspath::relative(Style::native(), root, &file))));
    Ok(format!("session: .ai/SESSION.md {how} \"{text}\"{kept}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revision_within_the_hour_rewrites_its_line() {
        const MINUTE: i64 = 60_000;
        let root = std::env::temp_dir().join(format!("kit-decision-note-{}", std::process::id())).to_string_lossy().into_owned();
        let _ = std::fs::remove_dir_all(&root);
        let env = Env::from_process();
        let note = |verb: &str, title: &str, at: i64| note_decision(&root, verb, "ZZ-D001", title, at, &env).unwrap();
        assert_eq!(note(DECIDED, "a", 0), "session: .ai/SESSION.md noted \"decided ZZ-D001: a\"");
        assert!(note(REVISED, "b", MINUTE).starts_with("session: .ai/SESSION.md noted \"revised ZZ-D001: b\"; previous kept at .ai/.session-backups/"));
        assert!(note(REVISED, "c", 50 * MINUTE).contains("line rewritten"));
        assert!(note(REVISED, "d", 200 * MINUTE).contains("SESSION.md noted"));
        let text = text_of(&join(&[&root, ".ai", "SESSION.md"])).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(text, "# SESSION\n\n- [1970-01-01 03:20] revised ZZ-D001: d\n- [1970-01-01 00:50] revised ZZ-D001: c\n- [1970-01-01 00:00] decided ZZ-D001: a\n");
    }
}
