//! What git's history holds of a file: a file whose bytes some reachable commit recorded at that very path can be given
//! back by git. Commits count that HEAD, a branch, a tag or a remote reaches; a stash counts for nothing.

use std::collections::{HashMap, HashSet};

use kit_base::exec::git_try_within;
use kit_base::Env;

use crate::tickets::tool_text::hash_of;

/// Paths of one git call, which has to fit a command line.
const CHUNK: usize = 100;
const LOG: [&str; 12] = ["--literal-pathspecs", "log", "HEAD", "--branches", "--tags", "--remotes", "--no-renames", "-m", "--format=", "--raw", "--no-abbrev", "-z"];

/// The id git gives a file of these bytes.
pub fn blob_id(bytes: &[u8]) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    hash_of(&object)
}

/// The bytes as they are, with LF and with CRLF endings.
pub fn endings(raw: Vec<u8>) -> Vec<Vec<u8>> {
    let lf = String::from_utf8_lossy(&raw).replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n").into_bytes();
    vec![raw, lf.into_bytes(), crlf]
}

fn read_log(log: &str, into: &mut HashMap<String, HashSet<String>>) {
    let mut parts = log.split('\0');
    while let Some(part) = parts.next() {
        let Some(meta) = part.trim_start_matches('\n').strip_prefix(':') else { continue };
        let (Some(id), Some(path)) = (meta.split(' ').nth(3), parts.next()) else { continue };
        into.entry(path.to_string()).or_default().insert(id.to_string());
    }
}

/// The ids of every blob a reachable commit recorded at each of the paths, seen from the top of the checkout. A path git
/// cannot answer for within `limit_ms` a call is left out.
pub fn recorded_blobs(root: &str, rels: &[&str], env: &Env, limit_ms: u64) -> HashMap<String, HashSet<String>> {
    let mut recorded = HashMap::new();
    for chunk in rels.chunks(CHUNK) {
        let args: Vec<&str> = LOG.iter().copied().chain(["--"]).chain(chunk.iter().copied()).collect();
        let log = git_try_within(&args, root, env, limit_ms);
        if log.ok {
            read_log(&log.out, &mut recorded);
        }
    }
    recorded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_the_one_git_gives() {
        assert_eq!(blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(blob_id(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    #[test]
    fn a_log_gives_every_id_of_a_path() {
        let mut found = HashMap::new();
        read_log(":100644 100644 aa bb M\0src/a b.rs\0\n:100644 000000 bb 00 D\0src/a b.rs\0:000000 100644 00 cc A\0c.rs\0", &mut found);
        assert_eq!(found["src/a b.rs"], HashSet::from(["bb".to_string(), "00".to_string()]));
        assert_eq!(found["c.rs"], HashSet::from(["cc".to_string()]));
    }

    #[test]
    fn text_is_read_with_both_line_ends() {
        assert_eq!(endings(b"a\r\nb\n".to_vec()), [b"a\r\nb\n".to_vec(), b"a\nb\n".to_vec(), b"a\r\nb\r\n".to_vec()]);
    }
}
