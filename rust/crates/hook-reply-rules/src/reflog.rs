//! What this clone committed itself since a time, read from HEAD's reflog: it records a made commit apart from history that
//! arrived by pull, fetch, checkout or merge. Starts no git.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::repo_fs;
use regex::Regex;

const TAIL_BYTES: u64 = 64 * 1024;
const MS_PER_SECOND: i64 = 1000;

static MADE_HERE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:commit\b|cherry-pick\b|.*\((?:pick|reword|squash|fixup|edit|continue)\))").expect("a fixed pattern"));

/// The commits, cherry-picks and rebase steps made at or after `since_ms`, each sha with the email it was made under.
/// `None` when there is no reflog to tell, or its tail neither holds one nor reaches back that far.
pub fn made_since(root: &str, since_ms: i64) -> Option<HashMap<String, String>> {
    let style = Style::native();
    let log = jspath::join(style, &[&jspath::dirname(style, &repo_fs::index_file(root)?), "logs", "HEAD"]);
    let mut file = File::open(log).ok()?;
    let length = file.metadata().ok()?.len();
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES))).ok()?;
    file.read_to_end(&mut bytes).ok()?;
    let mut made = HashMap::new();
    // `<old> <new> <name> <<email>> <seconds> <zone>\t<message>`, oldest first.
    for line in String::from_utf8_lossy(&bytes).lines().rev() {
        let Some((head, message)) = line.split_once('\t') else { continue };
        let mut from_end = head.rsplit(' ').skip(1);
        let Some(at) = from_end.next().and_then(|seconds| seconds.parse::<i64>().ok()) else { continue };
        if at.saturating_mul(MS_PER_SECOND) < since_ms {
            return Some(made);
        }
        if MADE_HERE.is_match(message) {
            let email = from_end.next().unwrap_or("").trim_matches(['<', '>']);
            made.insert(head.split(' ').nth(1).unwrap_or("").to_string(), email.to_string());
        }
    }
    (length > 0 && (length <= TAIL_BYTES || !made.is_empty())).then_some(made)
}

/// False only when the reflog was read and holds nothing made at or after `since_ms`.
pub fn may_have_committed(root: &str, since_ms: i64) -> bool {
    made_since(root, since_ms).is_none_or(|made| !made.is_empty())
}
