//! PreToolUse (Write|Edit): warns before an edit in a repo other than the session's that looks live
//! (hooks/tree-liveness.mjs): a recent commit, or changed files this session did not write. Never refuses.
//!
//! It matters only when the file's repo differs from the session's. Which repo is which, linked checkouts included, is
//! read from the folders; git is started only to read the other repo, at most once in [`RECHECK_MS`] while it is quiet.

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_session_rules::live_sessions::{liveness, LIVE_WINDOW_MIN};
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, paths, repo_fs};
use kit_store::exclusions::{exclude_footer, path_excluded};
use serde_json::{json, Map, Value};
use tree_changes::turns_of;

pub const CHECK: &dyn Check = &TreeLiveness;

const CHECK_ID: &str = "tree-liveness";
/// The turn-state slot of the quiet looks: repo id to the time git was asked.
const LOOKS_SLOT: &str = "tree-liveness-looks";
const RECHECK_MS: i64 = 60_000;
/// A look reads the log, the index and the status of the other repo, and the index of each submodule it holds.
const LOOK_BUDGET: Budget = Budget { ms: 2_000, starts: 8 };
const MAX_SHOWN: usize = 5;

pub struct TreeLiveness;

impl Check for TreeLiveness {
    fn name(&self) -> &'static str {
        "tree-liveness"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    /// Asked after the run: dear only for the run that recorded a look or a warning at this call's time.
    fn budget_for(&self, call: &Call) -> Budget {
        let looked = edited_file(call).and_then(|file| foreign(call, file)).is_some_and(|other| {
            let turns = turns_of(call);
            let at = |slot: &str, key: &str| turns.read(&other.session_root, slot).and_then(|s| s.get(key).and_then(Value::as_i64));
            at(LOOKS_SLOT, &other.id) == Some(call.clock.now_ms) || at(CHECK_ID, "ts") == Some(call.clock.now_ms)
        });
        if looked { LOOK_BUDGET } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        Ok(edited_file(call).and_then(|file| warning(call, file)).map_or_else(Answer::pass, |text| Answer::pass().note(&text)))
    }
}

fn edited_file(call: &Call) -> Option<&str> {
    let input = call.payload.tool_input();
    ["file_path", "path"].iter().find_map(|key| input.get(*key).and_then(Value::as_str).filter(|f| !f.is_empty()))
}

fn norm(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The identity of a repo, not of a checkout: linked checkouts share a common git folder.
fn repo_id(root: &str, call: &Call) -> String {
    let common = repo_fs::common_git_dir(root, &call.env).unwrap_or_else(|| {
        jstext::trim(&git(&["rev-parse", "--path-format=absolute", "--git-common-dir"], root, &call.env)).to_string()
    });
    if common.is_empty() { norm(root) } else { norm(&common) }
}

/// The repo of an edited file that is not the session's.
struct Foreign {
    session_root: String,
    target_root: String,
    id: String,
}

fn foreign(call: &Call, file: &str) -> Option<Foreign> {
    let env = &call.env;
    let session_root = paths::git_root(&call.cwd, env);
    let target_root = paths::git_root_of_file(&jspath::resolve(Style::native(), &call.cwd, &[file]), env);
    if session_root.is_empty() || target_root.is_empty() || norm(&session_root) == norm(&target_root) {
        return None;
    }
    if !paths::adopted(&session_root) && !paths::adopted(&target_root) {
        return None;
    }
    let id = repo_id(&target_root, call);
    if repo_id(&session_root, call) == id || path_excluded(&session_root, CHECK_ID, file) || path_excluded(&target_root, CHECK_ID, file) {
        return None;
    }
    Some(Foreign { session_root, target_root, id })
}

fn warning(call: &Call, file: &str) -> Option<String> {
    let env = &call.env;
    let Foreign { session_root, target_root, id } = foreign(call, file)?;
    let turns = turns_of(call);
    let prompt = turns.read(&session_root, "request-capture");
    let prompt = prompt.as_ref().and_then(|s| s.get("prompt")).and_then(Value::as_str).unwrap_or("").to_lowercase();
    let allowed = env.get("CLAUDE_KIT_ALLOW_LIVE_TREE").is_some_and(|v| ["1", "true", "yes"].iter().any(|yes| v.eq_ignore_ascii_case(yes)));
    let tagged = prompt.match_indices("[allow-live-tree").any(|(at, tag)| !prompt[at + tag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
    if allowed || tagged {
        return None;
    }
    // One warning for each other repo in a turn.
    let state = turns.read(&session_root, CHECK_ID);
    let mut warned = state.as_ref().and_then(|s| s.get("repos")).and_then(Value::as_array).cloned().unwrap_or_default();
    if warned.iter().any(|repo| repo.as_str() == Some(&id)) {
        return None;
    }
    let mut looks: Map<String, Value> = turns.read(&session_root, LOOKS_SLOT).and_then(|s| s.as_object().cloned()).unwrap_or_default();
    if looks.get(&id).and_then(Value::as_i64).is_some_and(|at| (0..RECHECK_MS).contains(&(call.clock.now_ms - at))) {
        return None;
    }
    let window = env.get("CLAUDE_KIT_LIVE_TREE_MINUTES").and_then(|v| v.trim().parse::<f64>().ok()).filter(|m| m.is_finite() && *m > 0.0);
    let found = liveness(&target_root, window.unwrap_or(LIVE_WINDOW_MIN), call.clock.now_ms, &turns, env);
    if found.commit.is_none() && found.dirty.is_empty() {
        looks.insert(id, Value::from(call.clock.now_ms));
        turns.write(&session_root, &Value::Object(looks), LOOKS_SLOT);
        return None;
    }
    warned.push(Value::from(id));
    turns.write(&session_root, &json!({ "ts": call.clock.now_ms, "repos": warned }), CHECK_ID);

    let mut lines = vec![
        String::new(),
        "WARNING: editing a file in ANOTHER repo that looks LIVE (KIT-T219).".to_string(),
        format!("  file:    {file}"),
        format!("  repo:    {target_root}"),
        format!("  session: {session_root}"),
        String::new(),
        "Evidence of a second session there:".to_string(),
    ];
    if let Some(commit) = &found.commit {
        lines.push(format!("  • HEAD {} is {} min old — \"{}\" ({})", commit.sha, commit.minutes, commit.subject, commit.author));
    }
    if !found.dirty.is_empty() {
        lines.push(format!("  • {} dirty path(s) this session did not write:", found.dirty.len()));
        lines.extend(found.dirty.iter().take(MAX_SHOWN).map(|path| format!("      {path}")));
        if found.dirty.len() > MAX_SHOWN {
            lines.push(format!("      +{} more", found.dirty.len() - MAX_SHOWN));
        }
    }
    lines.extend(
        [
            "",
            "That session's next commit can scoop your half-written edits into its own change.",
            "Coordinate with it: wait for it to land, then edit (never a worktree or copy — KIT-D039).",
            "",
            "Deliberate, logged escape: include [allow-live-tree: <reason>] in the prompt, or set",
            "CLAUDE_KIT_ALLOW_LIVE_TREE=1.",
        ]
        .map(String::from),
    );
    Some(lines.join("\n") + &exclude_footer(CHECK_ID, &call.transcript()))
}
