//! Whether a file holds bytes a commit recorded for that very path (hooks/lib/history-blobs.mjs). Commits are the ones HEAD,
//! a branch, a tag or a remote ref reach. Blob ids are computed here, so no clean filter runs; any git failure means "not
//! in history".

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::tool_writes::hash_of;
use regex::Regex;

const CHUNK: usize = 100;
const LOG_BUFFER_BYTES: usize = 256 * 1024 * 1024;
const HASH_MAX_BYTES: u64 = 1 << 20;
const REACHABLE: [&str; 4] = ["HEAD", "--branches", "--tags", "--remotes"];

static REGULAR_FILE_MODE: LazyLock<Regex> = LazyLock::new(|| Regex::new("^100(?:644|755)$").expect("a fixed pattern"));
static RAW_META: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^:[0-9]+ [0-9]+ [0-9a-f]+ ([0-9a-f]+) [^ \t\r\n]+$").expect("a fixed pattern"));

/// The id git gives a blob of `bytes`.
pub fn blob_id(bytes: &[u8]) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    hash_of(&object)
}

/// The file as on disk, with CRLF read as LF, and with LF written as CRLF; empty when unreadable or over 1 MiB.
pub fn variants(root: &str, rel: &str) -> Vec<Vec<u8>> {
    let path = jspath::join(Style::native(), &[root, rel]);
    if !std::fs::metadata(&path).is_ok_and(|meta| meta.len() <= HASH_MAX_BYTES) {
        return Vec::new();
    }
    let Ok(raw) = std::fs::read(path) else { return Vec::new() };
    let lf = String::from_utf8_lossy(&raw).replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    vec![raw, lf.into_bytes(), crlf.into_bytes()]
}

/// Path to blob id for the regular files of `rels` that HEAD records.
pub fn head_blobs(root: &str, rels: &[String], env: &Env) -> HashMap<String, String> {
    let mut blobs = HashMap::new();
    for chunk in rels.chunks(CHUNK) {
        let mut args = vec!["ls-tree", "-z", "HEAD", "--"];
        args.extend(chunk.iter().map(String::as_str));
        let listing = git_try(&args, root, env);
        if !listing.ok {
            continue;
        }
        for entry in listing.out.split('\0').filter(|entry| !entry.is_empty()) {
            let mut columns = entry.split('\t');
            let (Some(meta), Some(path)) = (columns.next(), columns.next()) else { continue };
            let mut fields = meta.split(' ');
            if let (Some(mode), Some("blob"), Some(id)) = (fields.next(), fields.next(), fields.next()) {
                if REGULAR_FILE_MODE.is_match(mode) {
                    blobs.insert(path.to_string(), id.to_string());
                }
            }
        }
    }
    blobs
}

/// Every blob id some reachable commit recorded at each of the paths.
fn recorded_blobs(root: &str, rels: &[&str], env: &Env) -> Option<HashMap<String, HashSet<String>>> {
    let mut args = vec!["--literal-pathspecs", "log"];
    args.extend(REACHABLE);
    args.extend(["--no-renames", "-m", "--format=", "--raw", "--no-abbrev", "-z", "--"]);
    args.extend(rels);
    let log = git_try(&args, root, env);
    if !log.ok || log.out.len() > LOG_BUFFER_BYTES {
        return None;
    }
    let mut blobs: HashMap<String, HashSet<String>> = HashMap::new();
    let parts: Vec<&str> = log.out.split('\0').collect();
    let mut at = 0;
    while at + 1 < parts.len() {
        if let Some(meta) = RAW_META.captures(parts[at].trim_start_matches('\n')) {
            let id = &meta[1];
            if id.bytes().any(|b| b != b'0') {
                blobs.entry(parts[at + 1].to_string()).or_default().insert(id.to_string());
            }
            at += 1;
        }
        at += 1;
    }
    Some(blobs)
}

/// The paths in `rels` whose bytes some reachable commit holds at that path.
pub fn committed_path_content(root: &str, rels: &[String], env: &Env) -> HashSet<String> {
    let wanted: Vec<(&str, Vec<String>)> = rels
        .iter()
        .map(|rel| (rel.as_str(), variants(root, rel).iter().take(2).map(|bytes| blob_id(bytes)).collect::<Vec<_>>()))
        .filter(|(_, ids)| !ids.is_empty())
        .collect();
    let mut found = HashSet::new();
    for chunk in wanted.chunks(CHUNK) {
        let paths: Vec<&str> = chunk.iter().map(|(rel, _)| *rel).collect();
        // Git cannot answer: nothing in this chunk is proven committed.
        let Some(recorded) = recorded_blobs(root, &paths, env) else { continue };
        for (rel, ids) in chunk {
            if recorded.get(*rel).is_some_and(|held| ids.iter().any(|id| held.contains(id))) {
                found.insert(rel.to_string());
            }
        }
    }
    found
}
