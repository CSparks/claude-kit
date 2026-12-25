//! One sync of a project's store into the data repo (hooks/sync-data.mjs), run off the reply's path. What it says is
//! left for the next Stop.

use std::fs;
use std::path::Path;

use hook_file_rules::data_repo::data_project_pathspec;
use kit_base::exec::{git, git_try};
use kit_base::iso_time::iso_string;
use kit_base::paths::central_data_root;
use kit_base::Env;
use kit_store::frameworks::block_once::{clear_sighting, first_sighting};
use kit_store::tickets::id_checks::{check_ids, regression_remedy};
use serde_json::json;

use crate::git::{Failure, Repo};
use crate::state::State;

/// What the next Stop says; `refuse` holds that Stop.
struct Said {
    text: String,
    refuse: bool,
}

fn advice(kind: &str) -> &'static str {
    match kind {
        "conflict" => "resolve the named files by hand: git fetch, git rebase origin/main in the data repo, then push",
        "blocked" => "commit or stash the named uncommitted edits, then the next Stop pushes",
        "fetch" => "check the network and the remote, then the next Stop pushes",
        "push" => "check the remote and credentials: git push in the data repo shows the refusal",
        "merge-commit" => "rebase the local history by hand in the data repo, then push",
        _ => "update git (merge-tree --write-tree needs 2.38 or newer) or rebase by hand",
    }
}

/// The alert orient shows each session until a push lands.
fn alert_file(env: &Env) -> std::path::PathBuf {
    let home = env.non_empty("CLAUDE_KIT_DATA_SYNC_HOME").map_or_else(|| Path::new(&env.home_dir()).join(".claude").join("data-sync"), Into::into);
    home.join("alert.txt")
}

fn pushed(repo: &Repo, earlier: u64, now_ms: i64) -> Result<String, Said> {
    let scope = format!("{}#push", repo.root);
    let alert = alert_file(repo.env);
    match repo.sync_push() {
        Ok(rebased) => {
            let _ = fs::remove_file(alert);
            clear_sighting(&scope, repo.env);
            let how = if rebased { " (rebased onto the remote's new commits)" } else { "" };
            Ok(if earlier > 0 {
                format!("[sync-data] pushed {earlier} earlier unpushed commit(s) of claude-kit-data{how}\n")
            } else {
                format!("[sync-data] committed + pushed claude-kit-data{how}\n")
            })
        }
        Err(Failure { kind, files, error }) => {
            let named = if files.is_empty() { String::new() } else { format!(" Files: {}.", files.join(", ")) };
            let line = format!(
                "DATA SYNC FAILED ({kind}): {} commit(s) of {} are NOT on the remote, so other machines cannot see them. {error}{named} Fix: {}.",
                repo.ahead_count(),
                repo.root,
                advice(kind)
            );
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(folder) = alert.parent() {
                let _ = fs::create_dir_all(folder);
            }
            let _ = fs::write(alert, format!("{} {line}\n", iso_string(now_ms)));
            let refuse = first_sighting(&scope, &format!("{kind}:{}", files.join(",")), repo.env);
            Err(Said { text: format!("[sync-data] {line}\n"), refuse })
        }
    }
}

/// The id integrity finding of a project's store; `None` when it is sound.
fn finding(project: &str) -> Option<String> {
    // A scan that cannot run lets the sync go on.
    let found = check_ids(&Path::new(project).join(".ai")).ok()?;
    if found.duplicates.is_empty() && found.mismatches.is_empty() && found.regression_gaps.is_empty() {
        return None;
    }
    let mut lines = vec![String::new(), "[sync-data] BLOCKED: .ai id integrity check failed — NOT committing.".to_string(), String::new()];
    lines.extend(found.duplicates.iter().map(|d| format!("  DUPLICATE {}: {}", d.id, d.files.join("  ·  "))));
    lines.extend(found.mismatches.iter().map(|m| format!("  MISMATCH {}: id '{}' != filename '{}'", m.file, m.fm_id, m.file_id)));
    lines.extend(found.regression_gaps.iter().map(|g| format!("  REGRESSION INCOMPLETE {} ({}): {}", g.id, g.file, g.reason)));
    lines.push(String::new());
    if !found.duplicates.is_empty() {
        lines.push("  DUPLICATE -> re-key one of the files: node <kit>/scripts/next-id.mjs <store>".to_string());
    }
    if !found.mismatches.is_empty() {
        lines.push("  MISMATCH  -> make the id and the filename agree: rename the file to <id>-<slug>.md, or set frontmatter `id:` to the filename's id. Canon is <KEY>-D###-slug.md (KIT-D011).".to_string());
    }
    if !found.regression_gaps.is_empty() {
        lines.push(format!("  REGRESSION INCOMPLETE -> {}", regression_remedy(&found.regression_gaps)));
    }
    Some(lines.join("\n"))
}

/// Every step is limited to this project's `projects/<name>` subtree and verified: a receipt is given only for what
/// happened.
fn sync(project: &str, env: &Env, now_ms: i64) -> Result<String, Said> {
    let Some(data) = central_data_root(project, env) else { return Ok(String::new()) };
    let mut warned = String::new();
    // Each distinct failure holds one Stop; a repeat is only said.
    let failure = |text: String| {
        let refuse = first_sighting(&format!("{project}#sync"), &text, env);
        Said { text, refuse }
    };
    let scope = data_project_pathspec(project, env).map_err(|e| failure(format!("[sync-data] commit FAILED — data repo NOT synced:\n{}\n", e.trim())))?;
    let pathspec: Vec<&str> = if scope.is_empty() {
        warned = format!("[sync-data] .ai does not resolve to {data}/projects/<name> — syncing the WHOLE data repo (may include other projects)\n");
        Vec::new()
    } else {
        vec!["--", &scope]
    };
    let repo = Repo { root: &data, env };
    let with = |head: &[&str]| -> Vec<String> { head.iter().chain(&pathspec).map(|s| s.to_string()).collect() };
    let run = |args: Vec<String>| {
        let args: Vec<&str> = ["-C", &data].into_iter().chain(args.iter().map(String::as_str)).collect();
        git_try(&args, &data, env)
    };
    let has_remote = !git(&["-C", &data, "remote"], &data, env).trim().is_empty();
    let status = run(with(&["status", "--porcelain"]));
    if !status.ok {
        return Err(failure(format!("{warned}[sync-data] commit FAILED — data repo NOT synced:\n{}\n", status.out.trim())));
    }
    if status.out.trim().is_empty() {
        let unpushed = if has_remote { repo.ahead_count() } else { 0 };
        return if unpushed > 0 { pushed(&repo, unpushed, now_ms).map(|text| warned + &text) } else { Ok(warned) };
    }
    if let Some(found) = finding(project) {
        if first_sighting(project, &found, env) {
            return Err(failure(format!("{warned}{found}\n\nFix the flagged item(s) then retry.\n")));
        }
        return Err(Said { text: format!("{warned}[sync-data] WARNING: the same id integrity finding as the last block is still unresolved — NOT committing (no re-block until it changes).\n"), refuse: false });
    }
    clear_sighting(project, env);
    let add: Vec<&str> = if scope.is_empty() { vec!["-C", &data, "add", "-A"] } else { vec!["-C", &data, "add", "--", &scope] };
    git(&add, &data, env);
    let subject = if scope.is_empty() { "sync: workflow data".to_string() } else { format!("sync: workflow data ({scope})") };
    let commit = run(with(&["commit", "-m", &subject]));
    if !commit.ok {
        return Err(failure(format!("{warned}[sync-data] commit FAILED — data repo NOT synced:\n{}\n", commit.out.trim())));
    }
    if !has_remote {
        return Ok(warned + "[sync-data] committed claude-kit-data (no remote configured — not pushed)\n");
    }
    pushed(&repo, 0, now_ms).map(|text| warned + &text)
}

/// Syncs, then leaves the words and the state the next Stop reads.
pub fn run(project: &str, env: &Env, now_ms: i64) {
    let Some(data) = central_data_root(project, env) else { return };
    let state = State::new(project, &data, env);
    if !state.lock() {
        return;
    }
    let covered = state.wanted();
    let failures = format!("{project}#sync");
    let said = match sync(project, env, now_ms) {
        Ok(text) => {
            clear_sighting(&failures, env);
            state.synced(&covered);
            Said { text, refuse: false }
        }
        Err(said) => said,
    };
    if !said.text.is_empty() {
        state.leave(&json!({ "text": said.text, "refuse": said.refuse }));
    }
    state.unlock();
}
