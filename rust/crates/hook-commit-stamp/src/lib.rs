//! PostToolUse (Bash|PowerShell): after a `git commit`, each ticket the subject says it implements gets a `(landed)`
//! History line (hooks/commit-stamp.mjs, KIT-T444). The ticket is found through the work-item database. Only a commit
//! starts a program: one `git log` for the sha and subject git gave the commit.

use std::path::Path;
use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext, paths};
use kit_shell::hits::git_calls::commit_call;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::cache::{self, Query};
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::store_writes::{record_store_write, stamp_of};
use kit_store::tickets::id_utils::read_id_config;
use kit_store::tickets::md_body::{append_under_section, stamp};
use regex::Regex;

pub const CHECK: &dyn Check = &CommitStamp;

const HOOK: &str = "commit-stamp";
const FIELD_SEP: char = '\u{1}';
const SUBJECT_MAX: usize = 120;
const MIN_SHA: usize = 7;
const ID: &str = r"[A-Z][A-Z0-9]+-[TDNQRE][0-9]{1,4}";

static IMPLEMENTS: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?i)(?-u:\b)implements\s+({ID}(?:\s*(?:,|and|&|\+)\s*{ID})*)")));
static CITED: LazyLock<Regex> = LazyLock::new(|| pattern(ID));
static TICKET_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"-T[0-9]+$"));
static LANDED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^- \[[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}\] \(landed\) ([0-9a-f]{7,40})(?-u:\b)"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

pub struct CommitStamp;

/// The ticket ids a subject says it implements (scripts/landed.mjs).
pub fn implemented_ids(subject: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for found in IMPLEMENTS.captures_iter(subject) {
        for id in CITED.find_iter(&found[1]).map(|m| m.as_str()) {
            if TICKET_ID.is_match(id) && !ids.iter().any(|held| held == id) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

/// The ticket text with the landing recorded, `None` when that sha is already there (scripts/landed.mjs).
pub fn stamp_landed(text: &str, sha: &str, subject: &str, now_ms: i64) -> Option<String> {
    let held = LANDED.captures_iter(text).any(|c| c[1].starts_with(sha) || sha.starts_with(&c[1]));
    if sha.len() < MIN_SHA || held {
        return None;
    }
    let one = subject.split(jstext::is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let clipped = String::from_utf16_lossy(&one.encode_utf16().take(SUBJECT_MAX).collect::<Vec<_>>());
    Some(append_under_section(text, "History", &format!("- [{}] (landed) {sha} {clipped}", stamp(now_ms))))
}

/// The ticket's file in the store whose key starts its id: the repo's own, else a registered project's.
fn ticket_file(call: &Call, root: &str, id: &str) -> Result<Option<String>, cache::Unavailable> {
    let Some((key, _)) = id.rsplit_once('-') else { return Ok(None) };
    let own = jspath::join(Style::native(), &[root, ".ai"]);
    let registry = || project_ai_dirs(&read_registry(&registry_path(&call.env))).into_iter().map(|(_, dir)| dir);
    let keyed = |dir: &String| read_id_config(Path::new(dir)).key == key;
    let Some(store) = Some(own).filter(keyed).or_else(|| registry().find(keyed)) else { return Ok(None) };
    let found = cache::items(&call.env, &Query { scope: key, stores: &["tickets"], ids: &[id], ..Query::default() })?;
    let files = found.into_iter().map(|item| jspath::join(Style::native(), &[&store, &item.file]));
    Ok(files.into_iter().find(|file| Path::new(file).is_file()))
}

fn may_commit(command: &str) -> bool {
    command.to_ascii_lowercase().contains("commit")
}

impl Check for CommitStamp {
    fn name(&self) -> &'static str {
        HOOK
    }

    fn check_id(&self) -> &'static str {
        "landed-stamp"
    }

    /// A commit starts one `git log`; every other call starts nothing.
    fn budget_for(&self, call: &Call) -> Budget {
        if may_commit(call.payload.command()) { Budget { ms: 500, starts: 1 } } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !may_commit(command) {
            return Ok(Answer::pass());
        }
        let shell = shell_of_tool(call.payload.tool_name());
        let Some(commit) = commit_call(command, shell, &call.cwd, &call.env) else { return Ok(Answer::pass()) };
        if commit.args.iter().any(|a| a == "--dry-run") || (commit.unparsed && command.contains("--dry-run")) {
            return Ok(Answer::pass());
        }
        let root = paths::git_root(&commit.dir, &call.env);
        if !paths::adopted(&root) {
            return Ok(Answer::pass());
        }
        let shown = exec::git(&["log", "-1", &format!("--format=%h{FIELD_SEP}%s")], &root, &call.env);
        let mut fields = jstext::trim(&shown).split(FIELD_SEP);
        let (sha, subject) = (fields.next().unwrap_or(""), fields.next().unwrap_or(""));
        let mut answer = Answer::pass();
        for id in implemented_ids(subject) {
            let file = match ticket_file(call, &root, &id) {
                Ok(Some(file)) => file,
                Ok(None) => {
                    answer = answer.warn(&format!("[commit-stamp] {id}: no ticket file found, not stamped\n"));
                    continue;
                }
                Err(why) => {
                    let said = cache::say_once(&call.env, call.payload.session_id(), &why);
                    return Ok(said.map_or(answer.clone(), |line| answer.warn(&line)));
                }
            };
            let text = String::from_utf8_lossy(&std::fs::read(&file)?).into_owned();
            let Some(next) = stamp_landed(&text, sha, subject, call.clock.now_ms) else { continue };
            let before = stamp_of(&file);
            std::fs::write(&file, next)?;
            record_store_write(&tree_changes::turns_of(call), &file, before, call.clock.now_ms);
            answer = answer.note(&format!("[commit-stamp] {id}: landed {sha}\n"));
        }
        Ok(answer)
    }
}
