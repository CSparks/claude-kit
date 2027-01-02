//! A commit takes no path another live writer holds uncommitted work in (hooks/lib/commit-agent-claims.mjs). Every
//! writer of a checkout shares one git index, so the per-writer claims are what tell two agents of a session apart.

use std::path::Path;

use hook_file_rules::git_refs::git_dirs;
use hook_file_rules::gitlinks::{gitlink_paths, staged_pin, tree_pin, worktree_pin};
use hook_file_rules::push_pins::pin_published;
use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::paths::adopted;
use kit_base::repo_fs::head_commit;
use kit_base::{jstext, Env};
use kit_store::agent_claims::{claim_conflicts, describe_writer, same_writer};
use kit_store::checkout_holder::{Claim, Entry, Holders};
use kit_store::frameworks::turn_writes::session_writes;
use kit_store::session_overlap::committed_since;
use kit_store::turn_state::TurnStore;
use serde_json::Value;

use crate::staged_patch::ROUTE;

const STORE_DIR: &str = ".ai/";
const MAX_SHOWN: usize = 10;
const POINTER_NOTE: &str =
    " (the pointer: that writer's commit inside the submodule moved it and no remote branch of the submodule holds it yet; push the submodule first)";

/// The committing writer and the checkout it commits in.
pub struct Writer<'a> {
    pub holders: Holders,
    pub tree: &'a str,
    pub session: &'a str,
    pub agent: &'a str,
    pub now_ms: i64,
    pub env: &'a Env,
}

pub struct Held {
    pub rel: String,
    pub claimants: Vec<Entry>,
    pointer: bool,
}

fn claims_path(claimant: &Entry, rel: &str) -> bool {
    claimant.get("claims").and_then(|claims| claims.get(rel)).is_some()
}

fn text<'e>(entry: &'e Entry, key: &str) -> &'e str {
    entry.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The commit a gitlink would record is one a remote branch of the submodule holds.
fn published(tree: &str, rel: &str, env: &Env) -> bool {
    let staged = staged_pin(tree, rel, env);
    let recorded = if !staged.is_empty() && staged != tree_pin(tree, "HEAD", rel, env) {
        staged
    } else {
        Some(worktree_pin(tree, rel, env)).filter(|pin| !pin.is_empty()).unwrap_or(staged)
    };
    !recorded.is_empty() && pin_published(tree, rel, &recorded, env)
}

/// Paths of `paths` held by another live writer.
pub fn foreign(writer: &Writer, paths: &[String]) -> std::io::Result<Vec<Held>> {
    if writer.holders.never_written() {
        return Ok(Vec::new());
    }
    let Writer { holders, tree, session, agent, now_ms, env } = writer;
    let live = holders.live_claimants(tree, *now_ms, true)?;
    let mine: Vec<&Entry> = live.iter().filter(|c| same_writer(c, session, agent)).collect();
    let links = gitlink_paths(tree, env);
    let mut found = Vec::new();
    for rel in paths.iter().filter(|rel| !rel.starts_with(STORE_DIR) && !mine.iter().any(|c| claims_path(c, rel))) {
        let pointer = links.contains(rel);
        if pointer && published(tree, rel, env) {
            continue;
        }
        let claimants = claim_conflicts(holders, tree, session, agent, rel, *now_ms, env)?;
        if !claimants.is_empty() {
            found.push(Held { rel: rel.clone(), claimants, pointer });
        }
    }
    Ok(found)
}

/// Staged paths a commit of the whole index would carry although this writer claims none of them, while another writer
/// is live.
pub fn unclaimed(writer: &Writer, turns: &TurnStore, paths: &[String]) -> std::io::Result<Vec<Held>> {
    if writer.holders.never_written() {
        return Ok(Vec::new());
    }
    let Writer { holders, tree, session, agent, now_ms, env } = writer;
    let live = holders.live_claimants(tree, *now_ms, true)?;
    let (mine, others): (Vec<Entry>, Vec<Entry>) = live.into_iter().partition(|c| same_writer(c, session, agent));
    if others.is_empty() {
        return Ok(Vec::new());
    }
    // A main thread no sibling agent shares its session with can trust the session's own write ledger.
    let ledger = if !agent.is_empty() || others.iter().any(|c| text(c, "session") == *session) {
        Vec::new()
    } else {
        session_writes(turns, tree, session)
    };
    // The end of an agent releases its claims; one that was resumed still knows its uncommitted work.
    let given_back = holders.given_back(tree, agent, *now_ms);
    let is_resumed_work = |rel: &str| given_back.get(rel).is_some_and(|head| !committed_since(tree, rel, head.as_str().unwrap_or(""), env));
    Ok(paths
        .iter()
        .filter(|rel| !rel.starts_with(STORE_DIR) && !ledger.contains(rel) && !mine.iter().any(|c| claims_path(c, rel)))
        .filter(|rel| !is_resumed_work(rel) || others.iter().any(|c| claims_path(c, rel)))
        .map(|rel| Held { rel: rel.clone(), claimants: others.iter().filter(|c| claims_path(c, rel)).cloned().collect(), pointer: false })
        .collect())
}

pub(crate) fn quoted(path: &str) -> String {
    if path.contains(jstext::is_space) { format!("\"{path}\"") } else { path.to_string() }
}

fn own_paths(paths: &[String], found: &[Held]) -> (String, usize) {
    let own: Vec<String> = paths.iter().filter(|p| !found.iter().any(|f| f.rel == **p)).map(|p| quoted(p)).collect();
    let listed = if own.is_empty() { "<your own paths>".to_string() } else { own[..own.len().min(MAX_SHOWN)].join(" ") };
    (listed, own.len())
}

fn holders_of(held: &Held) -> String {
    held.claimants.iter().map(describe_writer).collect::<Vec<_>>().join(" and ")
}

fn shown(list: Vec<String>) -> Vec<String> {
    let more = list.len().saturating_sub(MAX_SHOWN);
    let mut out: Vec<String> = list.into_iter().take(MAX_SHOWN).collect();
    if more > 0 {
        out.push(format!("  +{more} more"));
    }
    out
}

fn commit_line(message_arg: &str, paths: &[String], found: &[Held]) -> String {
    let (listed, count) = own_paths(paths, found);
    format!("  git commit {message_arg} -- {listed}{}", if count > MAX_SHOWN { " ..." } else { "" })
}

pub fn foreign_message(found: &[Held], paths: &[String], message_arg: &str, footer: &str) -> String {
    let rows = found.iter().map(|f| format!("  {}: {}{}", f.rel, holders_of(f), if f.pointer { POINTER_NOTE } else { "" })).collect();
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: {} path(s) this commit would take are uncommitted work of another live writer (KIT-T1256).", found.len()),
        String::new(),
    ];
    lines.extend(shown(rows));
    lines.extend([
        String::new(),
        "Every writer of this checkout shares one git index, so a bare `git commit` (or one after your `git add`) takes what".to_string(),
        "they staged under your message. A commit by explicit path takes only those paths and leaves their staged work staged:".to_string(),
        commit_line(message_arg, paths, found),
        "Do not `git restore --staged` their paths: that unstages their work.".to_string(),
        "Their paths intended (you are finishing that writer's work): add [commit-foreign: <reason>] to the message.".to_string(),
    ]);
    lines.extend(ROUTE.iter().map(ToString::to_string));
    lines.extend([String::new(), footer.to_string()]);
    lines.join("\n")
}

pub fn unclaimed_message(found: &[Held], staged: &[String], message_arg: &str, footer: &str) -> String {
    let claimed: Vec<String> = found.iter().filter(|f| !f.claimants.is_empty()).map(|f| format!("  {}: {}", f.rel, holders_of(f))).collect();
    let unrecorded: Vec<String> = found.iter().filter(|f| f.claimants.is_empty()).map(|f| format!("  {}", f.rel)).collect();
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: {} staged path(s) this commit takes that you do not claim, while another writer is live in this checkout (KIT-T1717).", found.len()),
        String::new(),
    ];
    if !claimed.is_empty() {
        lines.push("Claimed by another live writer:".to_string());
        lines.extend(shown(claimed));
    }
    if !unrecorded.is_empty() {
        lines.push("Staged by no recorded writer (a git rm, git mv or copy leaves no claim): another writer's, or yours; if it is yours, name it after `--`:".to_string());
        lines.extend(shown(unrecorded));
    }
    lines.extend([
        String::new(),
        "Every writer of this checkout shares one git index, so a bare `git commit` takes all of it under your message.".to_string(),
        "A commit by explicit path takes only those paths and leaves the rest staged:".to_string(),
        commit_line(message_arg, staged, found),
        "Do not `git restore --staged` their paths: that unstages their work.".to_string(),
        "Their paths intended (you are finishing that writer's work): add [commit-foreign: <reason>] to the message.".to_string(),
    ]);
    lines.extend(ROUTE.iter().map(ToString::to_string));
    lines.extend([String::new(), footer.to_string()]);
    lines.join("\n")
}

/// A commit made inside a submodule moves its pin in the superproject: the committing writer claims the gitlink there.
/// A repo whose `.git` is a folder is no submodule, and no git is asked.
pub fn claim_submodule_pin(writer: &Writer, sub_root: &str, label: &str) {
    if !git_dirs(sub_root).is_some_and(|_| Path::new(&jspath::join(Style::native(), &[sub_root, ".git"])).is_file()) {
        return;
    }
    let found = git_try(&["rev-parse", "--show-superproject-working-tree"], sub_root, writer.env);
    let superproject = jstext::trim(&found.out).to_string();
    if !found.ok || superproject.is_empty() || !adopted(&superproject) {
        return;
    }
    let real = |path: &str| jspath::realpath(path).map(|p| jspath::slashed(&p));
    let Some(rel) = real(&superproject).zip(real(sub_root)).and_then(|(top, sub)| sub.strip_prefix(&top)?.strip_prefix('/').map(str::to_string)) else {
        return;
    };
    let head = head_commit(&superproject);
    let Writer { holders, session, agent, now_ms, .. } = writer;
    holders.claim_file(&Claim { tree: &superproject, session, agent, label, rel: &rel, head: &head, now_ms: *now_ms });
}
