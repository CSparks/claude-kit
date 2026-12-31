//! One sync of a project's store into the data repo (hooks/sync-data.mjs), run off the reply's path. What it says is
//! left for the next Stop; what failed also stands in the alert orient shows until a sync lands.

use std::fs;
use std::io::{self, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use hook_file_rules::data_repo::data_project_pathspec;
use hook_file_rules::git_refs::git_dirs;
use kit_base::paths::central_data_root;
use kit_base::Env;
use kit_store::frameworks::block_once::{clear_sighting, first_sighting};
use kit_store::tickets::id_checks::{check_ids, regression_remedy};

use crate::alert::{self, PUSH_FAILED};
use crate::git::{unattended, Failure, Repo};
use crate::power_cut::{clear_dead_locks, damaged};
use crate::state::{Refs, State};
use crate::unfinished::none_open;
use crate::waiting::{long, watched, Step};

#[cfg(test)]
#[path = "worker_tests.rs"]
pub mod tests;

/// The copy a writer of a store file puts beside it and renames over it (`.SESSION.md.<pid>.tmp`).
const WRITERS_COPY: &str = ".*.tmp";

/// Has the repo's own list of ignored files name the writers' copies. An excluding pathspec is no substitute: one that
/// starts with a wildcard keeps `git add` out of every new folder.
fn ignore_writers_copies(data: &str) -> io::Result<()> {
    let dirs = git_dirs(data).ok_or(io::ErrorKind::NotFound)?;
    let folder = Path::new(&dirs.common).join("info");
    let list = fs::read_to_string(folder.join("exclude")).unwrap_or_default();
    if list.lines().any(|line| line == WRITERS_COPY) {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    let gap = if list.is_empty() || list.ends_with('\n') { "" } else { "\n" };
    fs::OpenOptions::new().create(true).append(true).open(folder.join("exclude"))?.write_all(format!("{gap}{WRITERS_COPY}\n").as_bytes())
}

/// What the next Stop says; `refuse` holds that Stop.
struct Said {
    text: String,
    refuse: bool,
}

fn advice(kind: &str) -> &'static str {
    match kind {
        "conflict" => "resolve the named files by hand: git fetch, git rebase origin/main in the data repo, then push",
        "blocked" => "commit or stash the named uncommitted edits, then the next Stop pushes",
        "in-the-way" => "move the named files out of the data repo or delete them, then the next Stop pushes",
        "left-out" => "put the commit back with the command above; the next Stop pushes it",
        "unfinished" => "finish or abort that work, then the next Stop pushes",
        "fetch" => "check the network and the remote, then the next Stop pushes",
        "push" => "check the remote and credentials: git push in the data repo shows the refusal",
        "merge-commit" => "rebase the local history by hand in the data repo, then push",
        "unsupported" => "update git (merge-tree --write-tree needs 2.38 or newer) or rebase by hand",
        "lost" => "compare the named files of HEAD with those of origin/main and rebase by hand in the data repo; the commits are untouched",
        _ => "nothing was pushed and the next Stop tries again; if it stays, run the named git command in the data repo",
    }
}

fn pushed(repo: &Repo, earlier: u64) -> Result<String, Said> {
    let scope = format!("{}#push", repo.root);
    match repo.sync_push() {
        Ok(rebased) => {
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
            let pending = repo.ahead().map_or_else(|_| "the unpushed".to_string(), |count| count.to_string());
            let line = format!("{PUSH_FAILED} ({kind}): {pending} commit(s) of {} are NOT on the remote, so other machines cannot see them. {error}{named} Fix: {}.", repo.root, advice(kind));
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            let refuse = first_sighting(&scope, &format!("{kind}:{}", files.join(",")), repo.env);
            Err(Said { text: format!("[sync-data] {line}\n"), refuse })
        }
    }
}

/// The id integrity finding of a project's store; `None` when it is sound. It reads the files, off the reply's path: the
/// database keys an item by its id, so the second file of a duplicate replaces the first there, and it holds neither
/// `provenance` nor `labels`.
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

/// Each distinct failure of a project holds one Stop; a repeat is only said.
fn failure(project: &str, env: &Env, text: String) -> Said {
    let refuse = first_sighting(&format!("{project}#sync"), &text, env);
    Said { text, refuse }
}

/// Every step is limited to this project's `projects/<name>` subtree and verified: `Ok` means that nothing is left to
/// commit or push, and a receipt is given only for what happened.
fn sync(project: &str, data: &str, env: &Env, step: &Step) -> Result<String, Said> {
    let unsynced = |why: &str| failure(project, env, format!("[sync-data] commit FAILED — data repo NOT synced:\n{}\n", why.trim()));
    let scope = data_project_pathspec(project, env).map_err(|why| unsynced(&why))?;
    let mut warned = String::new();
    if scope.is_empty() {
        warned = format!("[sync-data] .ai does not resolve to {data}/projects/<name> — syncing the WHOLE data repo (may include other projects)\n");
    }
    let repo = Repo { step: step.clone(), ..Repo::new(data, env) };
    let scoped: &[&str] = if scope.is_empty() { &[] } else { &["--", &scope] };
    let step = |args: &[&str]| repo.need(&[args, scoped].concat()).map_err(|failure| unsynced(&failure.error));
    let settled = || none_open(&repo).map_err(|failure| unsynced(&failure.error));
    settled()?;
    clear_dead_locks(data);
    // Without the rule a copy that is still there is synced as a file, which loses nothing.
    let _ = ignore_writers_copies(data);
    let has_remote = !repo.need(&["remote"]).map_err(|failure| unsynced(&failure.error))?.trim().is_empty();
    let changed = step(&["status", "--porcelain", "-z", "--untracked-files=all"])?;
    let damaged = damaged(data, &changed);
    if !damaged.is_empty() {
        return Err(unsynced(&format!(
            "changed file(s) are empty or hold zero bytes, as a power cut leaves them, and would replace the good ones everywhere: {}. `git show HEAD:<file>` in the data repo gives the last synced text.",
            damaged.join(", ")
        )));
    }
    let nothing_to_commit = |warned: String| {
        let unpushed = if has_remote { repo.ahead().map_err(|failure| unsynced(&failure.error))? } else { 0 };
        if unpushed > 0 { pushed(&repo, unpushed).map(|text| warned + &text) } else { Ok(warned) }
    };
    if changed.is_empty() {
        return nothing_to_commit(warned);
    }
    if let Some(found) = finding(project) {
        if first_sighting(project, &found, env) {
            return Err(failure(project, env, format!("{warned}{found}\n\nFix the flagged item(s) then retry.\n")));
        }
        return Err(Said { text: format!("{warned}[sync-data] WARNING: the same id integrity finding as the last block is still unresolved — NOT committing (no re-block until it changes).\n"), refuse: false });
    }
    clear_sighting(project, env);
    let subject = if scope.is_empty() { "sync: workflow data".to_string() } else { format!("sync: workflow data ({scope})") };
    // The reading above took its time.
    settled()?;
    // A store file moved or removed between git's look and its read fails the whole `add`; the next look does not see it.
    let add: &[&str] = if scope.is_empty() { &["add", "-A"] } else { &["add"] };
    if step(add).is_err() {
        settled()?;
        step(add)?;
    }
    // `add` stages nothing for a nested repository's own edits or a change another sync just took, and `commit` then
    // fails with the status of the whole data repo, other projects' files and all.
    if step(&["diff", "--cached", "--name-only"])?.trim().is_empty() {
        return nothing_to_commit(warned);
    }
    step(&["commit", "-m", &subject])?;
    if !has_remote {
        return Ok(warned + "[sync-data] committed claude-kit-data (no remote configured — not pushed)\n");
    }
    pushed(&repo, 0).map(|text| warned + &text)
}

/// Syncs when its turn comes, then leaves the words and the state the next Stop reads. A run that failed records no sync,
/// so the next Stop starts another.
pub fn run(project: &str, env: &Env, now_ms: i64) {
    let env = &unattended(&env.git_by_folder());
    let Some(data) = central_data_root(project, env) else { return };
    let state = State::new(project, &data, env);
    // Held until the words are left.
    let turn = state.turn();
    if matches!(turn, Ok(None)) {
        return;
    }
    let (covered, refs) = (state.wanted(), Refs::of(&data));
    let step = Step::default();
    let guarded = || {
        catch_unwind(AssertUnwindSafe(|| sync(project, &data, env, &step)))
            .unwrap_or_else(|_| Err(failure(project, env, "[sync-data] the sync crashed: the data repo may NOT be synced\n".to_string())))
    };
    let done = match &turn {
        Ok(_) => watched(&state, &step, &data, long(env), |text| alert::raise(project, text, env, now_ms), guarded),
        Err(error) => Err(failure(project, env, format!("[sync-data] the data repo was NOT synced: its lock cannot be taken: {error}\n"))),
    };
    match done {
        Ok(text) => {
            clear_sighting(&format!("{project}#sync"), env);
            alert::clear(project, env);
            state.synced(&covered, &refs);
            state.leave(&text, false, false);
        }
        Err(said) => {
            alert::raise(project, &said.text, env, now_ms);
            state.leave(&said.text, said.refuse, true);
        }
    }
}
