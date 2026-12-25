//! Whether this clone committed anything since a time, read from HEAD's reflog so that a turn without a commit starts
//! no git.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use kit_base::jspath::{self, Style};
use kit_base::repo_fs;
use regex::Regex;

const TAIL_BYTES: u64 = 64 * 1024;
const MS_PER_SECOND: i64 = 1000;

/// False only when the reflog was read and holds no commit, cherry-pick or rebase step made at or after `since_ms`.
pub fn may_have_committed(root: &str, since_ms: i64) -> bool {
    let Some(log) = repo_fs::index_file(root).map(|index| jspath::join(Style::native(), &[jspath::dirname(Style::native(), &index).as_str(), "logs", "HEAD"])) else {
        return true;
    };
    let Ok(mut file) = File::open(log) else { return true };
    let length = file.metadata().map_or(0, |meta| meta.len());
    let mut bytes = Vec::new();
    if length == 0 || file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES))).is_err() || file.read_to_end(&mut bytes).is_err() {
        return true;
    }
    let Ok(made) = Regex::new(r"^(?:commit\b|cherry-pick\b|.*\((?:pick|reword|squash|fixup|edit|continue)\))") else { return true };
    let text = String::from_utf8_lossy(&bytes);
    // `<old> <new> <name> <<email>> <seconds> <zone>\t<message>`, oldest first.
    for line in text.lines().rev() {
        let Some((head, message)) = line.split_once('\t') else { continue };
        let Some(at) = head.rsplit(' ').nth(1).and_then(|seconds| seconds.parse::<i64>().ok()) else { continue };
        if at * MS_PER_SECOND < since_ms {
            return false;
        }
        if made.is_match(message) {
            return true;
        }
    }
    length > TAIL_BYTES
}
