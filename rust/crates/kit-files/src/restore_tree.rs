//! `restore-tree <rev> <dir>...` puts folders as a revision had them, `restore-tree --back <dir>...` as HEAD has them. Files
//! of the revision are written and files it lacks are removed, but only where history can give the bytes back; any other
//! change in the folders refuses the whole run first. An older revision leaves the index alone, so a commit takes none of
//! it; HEAD sets the index entries of its files too.

mod plan;
mod repo;

use kit_store::command::{Answer, Call, FAILED};

use crate::{refused, said};
use plan::{emptied, Plan, STAGED};
use repo::Repo;

const USAGE: &str = "usage: restore-tree [--dry-run] <rev> <dir> [<dir> ...]   |   restore-tree [--dry-run] --back <dir> [<dir> ...]";
const BACK: &str = "--back";
const DRY_RUN: &str = "--dry-run";
const HEAD: &str = "HEAD";
const FILES_SHOWN: usize = 20;
const SHORT_ID: usize = 10;

struct Typed {
    rev: String,
    folders: Vec<String>,
    is_back: bool,
    is_dry_run: bool,
}

fn typed(args: &[String]) -> Result<Typed, String> {
    let (flags, mut words): (Vec<String>, Vec<String>) = args.iter().cloned().partition(|arg| arg.starts_with("--"));
    if let Some(unknown) = flags.iter().find(|flag| *flag != BACK && *flag != DRY_RUN) {
        return Err(format!("unknown option {unknown}; {USAGE}"));
    }
    let has = |name: &str| flags.iter().any(|flag| flag == name);
    let is_back = has(BACK);
    let rev = if is_back || words.is_empty() { HEAD.to_string() } else { words.remove(0) };
    if rev.is_empty() || words.is_empty() {
        return Err(USAGE.to_string());
    }
    Ok(Typed { rev, folders: words, is_back, is_dry_run: has(DRY_RUN) })
}

fn shown(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.map(|item| format!("  {item}")).collect();
    let more = items.len().checked_sub(FILES_SHOWN).filter(|more| *more > 0).map(|more| format!("  +{more} more"));
    items.into_iter().take(FILES_SHOWN).chain(more).collect::<Vec<_>>().join("\n")
}

fn refusal(plan: &Plan, folders: &str) -> String {
    format!(
        "refused, nothing changed: no commit holds the bytes of {} file(s), so the restore would destroy them:\n{}\n  Commit them (or move them out of {folders}), then run it again.",
        plan.refuse.len(),
        shown(plan.refuse.iter().map(|(path, why)| format!("{path}  ({why})")))
    )
}

fn run_typed(call: &Call, typed: &Typed) -> Result<String, String> {
    let repo = Repo::of(&call.cwd, &call.env)?;
    let folders = repo.folders(call, &typed.folders)?;
    let commit = repo.commit(&typed.rev)?;
    let is_head = commit == repo.commit(HEAD)?;
    let target = repo.blobs(&commit, &folders)?;
    let (found, judged) = repo.found(&folders, &target)?;
    let mut plan = plan::plan(target.keys(), &found);
    let is_tracked = |path: &&String| found.get(*path).is_some_and(|found| found.is_tracked);
    if is_head {
        let reset: Vec<String> = plan.write.iter().chain(&plan.remove).cloned().collect();
        plan.refuse.extend(repo.staged_only(&reset, &folders)?.into_iter().map(|path| (path, STAGED)));
    }
    let named = folders.join(", ");
    if !plan.refuse.is_empty() {
        return Err(refusal(&plan, &named));
    }

    let summary = format!("{} written, {} removed, {} left (untracked, in no commit)", plan.write.len(), plan.remove.len(), plan.leave.len());
    let place = if typed.is_back { "back at HEAD".to_string() } else { format!("at {}", &commit[..SHORT_ID]) };
    if typed.is_dry_run {
        let steps = plan.write.iter().map(|path| format!("write {path}")).chain(plan.remove.iter().map(|path| format!("remove {path}")));
        return Ok(format!("restore-tree (dry run, nothing changed): {named} {place}: {summary}\n{}\n", shown(steps)));
    }
    repo.check_folders(plan.remove.iter().chain(&plan.write).map(String::as_str))?;
    repo.remove(&plan.remove, &emptied(&plan.remove, &folders), &judged)?;
    if is_head {
        repo.unstage(&plan.remove.iter().filter(is_tracked).map(String::as_str).collect::<Vec<_>>())?;
    }
    repo.check_out(&commit, &plan.write, is_head, &judged)?;
    let left = if plan.leave.is_empty() { String::new() } else { format!("left alone:\n{}\n", shown(plan.leave.iter().cloned())) };
    let way_back = if typed.is_back { String::new() } else { format!("  return them with: restore-tree --back {}\n", typed.folders.join(" ")) };
    Ok(format!("restore-tree: {named} {place}: {summary}\n{left}{way_back}"))
}

pub fn run(call: &Call) -> Option<Answer> {
    let done = typed(&call.args).and_then(|typed| run_typed(call, &typed));
    Some(done.map_or_else(|why| refused(FAILED, format!("restore-tree: {why}\n")), said))
}
