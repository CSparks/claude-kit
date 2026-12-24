//! Who last wrote a file outside every adopted repo, so `git commit -F <file>` never commits a message another agent
//! left there (hooks/lib/message-file-owner.mjs). Machine-local turn state; every path fails open: a file with no
//! record, or one whose content changed since the tool wrote it (a shell rewrite), has no owner to judge.

use kit_base::jspath::{resolve, Style};
use kit_base::short_names::expand_short_names;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::tool_writes::same_writer_id;
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

use crate::pattern::slashed;

const STATE_ROOT: &str = "file-writers";
const SLOT: &str = "files";
const RECORDS_MAX: usize = 5000;

fn key_of(file: &str, cwd: &str) -> String {
    expand_short_names(&slashed(&resolve(Style::native(), cwd, &[file]))).to_lowercase()
}

/// Notes that `writer`'s Write or Edit left `hash` in `file`.
pub fn record_file_write(turns: &TurnStore, file: &str, hash: &str, writer: &str, cwd: &str) {
    if !file.is_empty() && !hash.is_empty() && !writer.is_empty() {
        turns.append_record(STATE_ROOT, SLOT, &json!({ "f": key_of(file, cwd), "h": hash, "w": writer }));
    }
}

/// The other writer whose tool last left `hash` in `file`, empty when none.
pub fn foreign_message_writer(turns: &TurnStore, file: &str, hash: &str, writer: &str, cwd: &str) -> String {
    let key = key_of(file, cwd);
    let records = turns.read_records(STATE_ROOT, SLOT);
    let last = records.iter().rev().take(RECORDS_MAX).find(|r| r.get("f").and_then(Value::as_str) == Some(&key));
    let Some(last) = last else { return String::new() };
    let owner = last.get("w").and_then(Value::as_str).unwrap_or("");
    let same_content = last.get("h").and_then(Value::as_str) == Some(hash);
    if same_content && !same_writer_id(owner, writer) { owner.to_string() } else { String::new() }
}

/// The block message, empty when the committer may use the file.
pub fn message_file_problem(turns: &TurnStore, file: &str, writer: &str, footer: &str, cwd: &str) -> String {
    let hash = content_hash_of("", &resolve(Style::native(), cwd, &[file]));
    let owner = foreign_message_writer(turns, file, &hash, writer, cwd);
    if owner.is_empty() {
        return String::new();
    }
    [
        "",
        &format!("BLOCKED: the commit message file {file} was last written by another agent ({owner}), not by you (KIT-T1135)."),
        "",
        "The agents of one session share one scratchpad, so a fixed name like msg.txt is overwritten by whoever wrote it last and",
        "the commit would carry their message. Write your message to a name only you use, with the Write tool, then commit with it:",
        "  <scratchpad>/commit-<ticket id>-<six random characters>.txt",
        "",
        footer,
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn another_writers_message_file_is_refused_until_it_changes() {
        let temp = TempDir::new("message-owner");
        let turns = TurnStore { dir: temp.path("turns"), uid: None, dry_run: false };
        let file = temp.write("msg.txt", "theirs");
        let cwd = temp.path("");
        record_file_write(&turns, &file, &content_hash_of("", &file), "s|a", &cwd);
        assert!(message_file_problem(&turns, &file, "s|a", "F", &cwd).is_empty());
        let block = message_file_problem(&turns, "msg.txt", "s|b", "F", &cwd);
        assert!(block.contains("last written by another agent (s|a)") && block.ends_with("\n\nF"), "{block}");
        temp.write("msg.txt", "rewritten by a shell");
        assert!(message_file_problem(&turns, &file, "s|b", "F", &cwd).is_empty());
    }
}
