//! One dated line per landed commit in the `SESSION.md` anchor (hooks/lib/anchor-landings.mjs), and what else a turn
//! landed that the anchor should name. A turn whose reflogs hold no commit starts no git here.

use std::collections::HashSet;
use std::path::Path;

use hook_core::Call;
use hook_reply_rules::landed_commits::{commit_state, commits_since, made_locally, submodules_of, touches_project_files, Commit, Window, TURN_SKEW_MS};
use hook_reply_rules::reflog::may_have_committed;
use hook_reply_rules::stop::or_empty;
use kit_base::exec::git;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::cache::{project_items, Query, Unavailable};
use kit_store::t_session::{write_session, WriteOptions};
use regex::Regex;

const SHA_CHARS: usize = 7;
const SUBJECT_MAX: usize = 100;
const LABEL_MAX: usize = 60;
const NESTED_MAX: usize = 4;
/// Stores whose writes are work the anchor should name; tickets and inbox are bookkeeping.
const WORK_STORES: [&str; 3] = ["decisions", "notes", "questions"];
const NOT_WORK: [&str; 5] = ["README", "_TEMPLATE", "INDEX", "REGRESSIONS", "SUPERSEDED"];
const MS_PER_SEC: i64 = 1000;

fn short(sha: &str) -> &str {
    sha.get(..SHA_CHARS).unwrap_or(sha)
}

/// True when the anchor already carries a line for the commit.
fn is_noted(store: &str, sha: &str) -> bool {
    let anchor = jspath::join(Style::native(), &[store, ".ai", "SESSION.md"]);
    let text = std::fs::read(anchor).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    Regex::new(&format!(r"(?-u:\b)landed (?:[^\s]+@)?{}", regex::escape(short(sha)))).is_ok_and(|re| re.is_match(&text))
}

/// The anchor is trusted context for every later session, so a subject enters it as plain quoted text.
fn safe_subject(subject: &str) -> String {
    let plain = match Regex::new(r"[\p{C}<>`\[\]*#|\\]") {
        Ok(unsafe_chars) => unsafe_chars.replace_all(subject, " ").replace('"', "'"),
        Err(_) => String::new(),
    };
    let text = plain.split(jstext::is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let units: Vec<u16> = text.encode_utf16().collect();
    match units.len() > SUBJECT_MAX {
        true => format!("\"{}…\"", String::from_utf16_lossy(&units[..SUBJECT_MAX - 1])),
        false => format!("\"{text}\""),
    }
}

fn note_line(call: &Call, root: &str, label: &str, commit: &Commit) -> String {
    let ids = if commit.ids.is_empty() { String::new() } else { format!(" ({})", commit.ids.join(", ")) };
    format!("landed {label}{} {}{ids}: {}", short(&commit.sha), safe_subject(&commit.subject), commit_state(root, &commit.sha, &call.env))
}

/// The label a submodule's lines carry; None when its path is not plain or leads out of the repo, for `.gitmodules`
/// is repo content.
fn label_of(store: &str, root: &str) -> Option<String> {
    let style = Style::native();
    let relative = jspath::relative(style, store, root).replace('\\', "/");
    let real = |path: &str| jspath::realpath(path).unwrap_or_else(|| path.to_string());
    let inside = jspath::relative(style, &real(store), &real(root));
    let plain = !relative.is_empty()
        && relative.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-'))
        && relative.len() <= LABEL_MAX
        && !relative.split('/').any(|part| part == "..")
        && !jspath::is_absolute(style, &relative);
    (plain && !inside.starts_with("..") && !jspath::is_absolute(style, &inside)).then(|| format!("{relative}@"))
}

/// The submodule folders `.gitmodules` names, read from the file, so a turn without a commit asks git nothing.
fn named_submodules(call: &Call, root: &str, depth: usize) -> Vec<String> {
    let Some(text) = call.file_text(&jspath::join(Style::native(), &[root, ".gitmodules"])) else { return Vec::new() };
    let mut found = Vec::new();
    for line in text.lines() {
        let Some((key, path)) = line.split_once('=') else { continue };
        if key.trim() != "path" || depth >= NESTED_MAX {
            continue;
        }
        let folder = jspath::resolve(Style::native(), root, &[path.trim()]);
        if label_of(root, &folder).is_some() && Path::new(&folder).join(".git").exists() {
            found.extend(named_submodules(call, &folder, depth + 1));
            found.push(folder);
        }
    }
    found
}

/// False only when no reflog of the repo or a submodule holds a commit made since the turn started.
pub fn may_have_landed(call: &Call, store: &str, turn_start_ms: i64) -> bool {
    let since = turn_start_ms - TURN_SKEW_MS;
    // A repo without a commit has no reflog to read and nothing to note.
    if call.head().is_empty() {
        return false;
    }
    may_have_committed(store, since) || named_submodules(call, store, 0).iter().any(|root| may_have_committed(root, since))
}

/// The commits this clone made itself this turn that touch project files and are not noted yet, each with its line.
fn unnoted(call: &Call, store: &str, turn_start_ms: i64) -> Vec<(String, String)> {
    let window = Window { since_ms: turn_start_ms, skew_ms: TURN_SKEW_MS, author: "", own_only: false };
    let mut pending = Vec::new();
    let mut roots = vec![store.to_string()];
    roots.extend(submodules_of(store, &call.env));
    for root in roots {
        let label = if root == store { String::new() } else { match label_of(store, &root) { Some(label) => label, None => continue } };
        let made: HashSet<String> = made_locally(&root, window.since_ms, window.skew_ms, &call.env);
        let email = git(&["-C", &root, "config", "user.email"], &call.cwd, &call.env).trim().to_string();
        let own = |c: &Commit| made.contains(&c.sha) && c.committed_ms <= call.clock.now_ms + TURN_SKEW_MS && (email.is_empty() || c.author_email == email);
        let fresh: Vec<Commit> = commits_since(&root, &window, &call.env)
            .into_iter()
            .filter(|c| own(c) && touches_project_files(&root, &c.sha, &call.env) && !is_noted(store, &c.sha))
            .collect();
        pending.extend(fresh.iter().rev().map(|c| (note_line(call, &root, &label, c), c.sha.clone())));
    }
    pending
}

/// Writes the unnoted landings into the anchor and returns their shas. A gate dry run only reports them.
pub fn note_landings(call: &Call, store: &str, turn_start_ms: i64) -> Vec<String> {
    if turn_start_ms == 0 || !Path::new(store).join(".ai").exists() {
        return Vec::new();
    }
    let dry = is_gate_dry_run(&call.env);
    let mut shas = Vec::new();
    for (line, sha) in unnoted(call, store, turn_start_ms) {
        // Nothing is noted once the answer can no longer arrive.
        if call.time_is_up() {
            break;
        }
        if !dry {
            let options = WriteOptions { append: false, replace: false, from_file: false, now_ms: call.clock.now_ms, backup: false };
            if write_session(store, &line, &options, &call.env).is_err() || !is_noted(store, &sha) {
                continue;
            }
        }
        shas.push(sha);
    }
    shas
}

fn store_edit(call: &Call, store: &str, oldest_ms: f64) -> Result<Option<&'static str>, Unavailable> {
    let items = or_empty(&call.env, store, project_items(&call.env, store, Query { stores: &WORK_STORES, ..Query::default() }))?;
    let fresh = |folder: &str| {
        items.iter().any(|(item, _)| {
            let name = item.file.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')).filter(|name| !name.contains('/'));
            let counted = name.is_some_and(|name| {
                let upper = name.to_ascii_uppercase();
                let bare = |word: &str| upper.strip_prefix(word).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
                name.ends_with(".md") && !NOT_WORK.iter().any(|word| bare(word))
            });
            counted && item.mtime_ms >= oldest_ms
        })
    };
    Ok(WORK_STORES.into_iter().find(|folder| fresh(folder)))
}

/// What meaningful work landed this turn: a commit not noted in the anchor, else a write into a durable store.
pub fn work_since(call: &Call, store: &str, turn_start_ms: i64, noted: &[String]) -> Result<Option<String>, Unavailable> {
    let oldest = turn_start_ms - TURN_SKEW_MS;
    if !call.head().is_empty() && may_have_committed(store, oldest) {
        let ask = |args: &[&str]| git(&[&["-C", store][..], args].concat(), &call.cwd, &call.env).trim().to_string();
        let made_at = ask(&["log", "-1", "--format=%ct"]).parse::<i64>().ok();
        if made_at.is_some_and(|at| at * MS_PER_SEC >= oldest) {
            let head = ask(&["rev-parse", "HEAD"]);
            if touches_project_files(store, "HEAD", &call.env) && !noted.contains(&head) && !is_noted(store, &head) {
                return Ok(Some("a commit".to_string()));
            }
        }
    }
    Ok(store_edit(call, store, oldest as f64)?.map(|folder| format!("a {folder} edit")))
}
