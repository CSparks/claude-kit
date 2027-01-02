//! Keeps the anchor short: the newest dated entries stay, older ones move to `.ai/SESSION-ARCHIVE.md`, newest first.
//! What is no dated entry (a title, a heading) stays where it is.

use std::fs;

use kit_base::Env;

use crate::store_writes::write_as_verb;

/// Entries move once they start past this many lines.
const KEEP_LINES: usize = 60;
/// Entries also move once they start past this many bytes: long one-line entries fill a screen in few lines.
const KEEP_BYTES: usize = 8_000;
/// The newest entries stay whatever their length.
const KEEP_ENTRIES: usize = 3;
const ARCHIVE: &str = "SESSION-ARCHIVE.md";
const TITLE: &str = "# SESSION ARCHIVE\n\n";

fn starts_entry(line: &str) -> bool {
    line.strip_prefix("- [").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

struct Split {
    kept: String,
    moved: String,
    entries_moved: usize,
}

/// The anchor as it stays and the entries that leave it; None when none do.
fn split(text: &str) -> Option<Split> {
    let (mut kept, mut moved) = (Vec::new(), Vec::new());
    let (mut entries, mut entries_moved, mut bytes, mut leaving) = (0, 0, 0, false);
    for line in text.split('\n') {
        if starts_entry(line) {
            entries += 1;
            leaving = entries > KEEP_ENTRIES && (kept.len() >= KEEP_LINES || bytes >= KEEP_BYTES);
            entries_moved += usize::from(leaving);
        } else if line.starts_with('#') {
            leaving = false;
        }
        if leaving {
            moved.push(line);
        } else {
            bytes += line.len() + 1;
            kept.push(line);
        }
    }
    let moved = moved.join("\n");
    if moved.is_empty() {
        return None;
    }
    Some(Split { kept: format!("{}\n", kept.join("\n").trim_end()), moved: format!("{}\n", moved.trim_end()), entries_moved })
}

/// Moves the old entries of the anchor at `path` to the archive in `dir`. The archive is written first, so a failure
/// between the two writes leaves an entry in both and loses none. Answers how many entries moved.
pub(super) fn roll(env: &Env, dir: &str, path: &str, now_ms: i64) -> std::io::Result<usize> {
    let text = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    let Some(Split { kept, moved, entries_moved }) = split(&text) else { return Ok(0) };
    let archive = super::join(&[dir, ARCHIVE]);
    let before = match fs::read(&archive) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let older = before.strip_prefix(TITLE).unwrap_or(&before);
    write_as_verb(env, &archive, &format!("{TITLE}{moved}{older}"), now_ms)?;
    write_as_verb(env, path, &kept, now_ms)?;
    Ok(entries_moved)
}

#[cfg(test)]
mod tests {
    use super::{split, KEEP_LINES};

    fn entries(from: usize, to: usize) -> String {
        (from..to).rev().map(|n| format!("- [2026-01-01 00:00] entry {n}\n  and its second line\n")).collect()
    }

    #[test]
    fn old_entries_leave_and_every_line_is_in_one_of_the_two() {
        let text = format!("# SESSION\n\n{}## Standing notes\nkept\n", entries(0, KEEP_LINES));
        let super::Split { kept, moved, .. } = split(&text).expect("over its length");
        assert!(kept.starts_with(&format!("# SESSION\n\n- [2026-01-01 00:00] entry {}\n", KEEP_LINES - 1)), "{kept}");
        assert!(kept.ends_with("## Standing notes\nkept\n"), "{kept}");
        assert!(kept.lines().count() < KEEP_LINES + 6, "{}", kept.lines().count());
        assert!(moved.ends_with("entry 0\n  and its second line\n"), "{moved}");
        assert_eq!(kept.lines().count() + moved.lines().count(), text.lines().count());
    }

    #[test]
    fn a_short_anchor_stays_whole_and_so_do_the_newest_entries_of_a_long_one() {
        assert!(split(&format!("# SESSION\n\n{}", entries(0, 3))).is_none());
        let long = "  detail\n".repeat(KEEP_LINES);
        let text: String = (0..3).map(|n| format!("- [2026-01-01 00:00] entry {n}\n{long}")).collect();
        assert!(split(&text).is_none());
    }

    #[test]
    fn long_one_line_entries_leave_by_their_bytes() {
        let text: String = (0..20).map(|n| format!("- [2026-01-01 00:00] entry {n} {}\n", "x".repeat(1_000))).collect();
        let split = split(&text).expect("over its bytes");
        assert_eq!((split.kept.lines().count(), split.entries_moved), (8, 12));
    }
}
