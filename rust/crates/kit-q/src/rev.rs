//! `q code <text> --rev <rev>`: a search of the files of a commit (scripts/q-rev.mjs). They are read from git into a scratch
//! folder, searched there and removed; the checkout and the index are never touched.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use kit_base::jspath;
use kit_base::local_path::LocalPath;
use kit_store::exclusions::glob_to_regexp;
use regex::Regex;

use crate::ctx::{dirname, Ctx};
use crate::filter::is_glob;
use crate::flags::Flags;
use crate::index::Index;
use crate::rev_git::{list_tree, read_blobs, repo_top, resolve_rev};
use crate::row::Row;
use crate::scan_dir::scan_rows;
use crate::target::repo_relative;
use crate::{Rows, Stop};

const MAX_BLOB_BYTES: u64 = 5_000_000;
const BYTES_PER_MB: u64 = 1_000_000;
const MAX_FILES: usize = 50_000;
const SHORT_COMMIT: usize = 8;
const NAMES_SHOWN: usize = 3;

/// A place split into its path and what names the line in it.
static PLACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)((?::[0-9]+(?:-[0-9]+)?)|(?:-[0-9]+))$").expect("a pattern of this crate compiles"));

/// The scratch folder, removed with its content when the search is over.
struct Scratch(LocalPath);

impl Scratch {
    fn new(ctx: &Ctx) -> Result<Scratch, Stop> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        let dir = ctx.local(&ctx.env.temp_dir(), &format!("q-rev-{}-{stamp}", std::process::id())).map_err(Stop::Message)?;
        fs::create_dir(dir.as_str()).map_err(Stop::message)?;
        Ok(Scratch(dir))
    }

    /// Writes one file of the commit. False when its path names no file inside the folder, which a commit made by hand can hold.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<bool> {
        let is_inside = |file: &LocalPath| file.as_str().strip_prefix(self.0.as_str()).is_some_and(|rest| rest.starts_with(['/', '\\']));
        let Some(file) = self.0.join(path).filter(is_inside) else { return Ok(false) };
        fs::create_dir_all(dirname(file.as_str()))?;
        fs::write(file.as_str(), bytes)?;
        Ok(true)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A scratch folder that stays is harmless.
        let _ = fs::remove_dir_all(self.0.as_str());
    }
}

fn wanted_files(top: &str, commit: &str, specs: &[String], ctx: &Ctx) -> Vec<(String, u64)> {
    let is_literal = !specs.iter().any(|spec| is_glob(spec));
    if is_literal {
        return list_tree(top, commit, specs, &ctx.env);
    }
    let tests: Vec<(Option<Regex>, String)> =
        specs.iter().map(|spec| (is_glob(spec).then(|| glob_to_regexp(spec)).flatten(), spec.trim_end_matches('/').to_string())).collect();
    let is_wanted = |path: &str| {
        tests.iter().any(|(glob, spec)| match glob {
            Some(glob) => glob.is_match(path),
            None => path == spec || path.strip_prefix(spec.as_str()).is_some_and(|rest| rest.starts_with('/')),
        })
    };
    list_tree(top, commit, &[], &ctx.env).into_iter().filter(|(path, _)| is_wanted(path)).collect()
}

/// Rows with the revision after each path, and named instead of the scratch folder in the notes.
fn tagged(rows: Vec<Row>, scratch: &str, present: &HashSet<String>, rev: &str, commit: &str) -> Vec<Row> {
    let naming = format!("{rev} ({})", commit.get(..SHORT_COMMIT).unwrap_or(commit));
    let place = |loc: &str| {
        if present.contains(loc) {
            return format!("{loc}@{rev}");
        }
        let parts = PLACE.captures(loc).filter(|parts| present.contains(&parts[1]));
        parts.map_or_else(|| loc.to_string(), |parts| format!("{}@{rev}{}", &parts[1], &parts[2]))
    };
    rows.into_iter().map(|row| if row.is_note() { row.retold(|text| text.replace(scratch, &naming)) } else { row.moved(place) }).collect()
}

pub fn rows(ctx: &Ctx, verb: &str, flags: &Flags, root: &str, rev: &str, search: impl FnOnce(&str, Rc<Index>) -> Rows) -> Rows {
    let note = |text: String| Ok(vec![Row::scanned(text)]);
    if verb != "code" {
        return note(format!("q {verb}: --rev works with q code only; q lines <file> --rev <rev> reads a file at a revision"));
    }
    if flags.project.is_some() || flags.dir.is_some() || flags.repo.is_some() {
        return note("q code --rev searches the repo you stand in; run it from that repo instead of --dir, --repo or --project".to_string());
    }
    let top = repo_top(root, &ctx.env);
    let found = top.as_ref().and_then(|top| resolve_rev(top, rev, &ctx.env)).zip(top.clone());
    let Some((commit, top)) = found else {
        return note(format!("q code --rev: unknown revision '{rev}' (a commit, branch, tag or HEAD~1 of {})", top.as_deref().unwrap_or(root)));
    };
    let specs: Vec<String> = flags.paths.iter().map(|path| repo_relative(&top, path)).map(|path| path.strip_prefix("./").unwrap_or(&path).to_string()).collect();
    let files = wanted_files(&top, &commit, &specs, ctx);
    if files.is_empty() {
        let short = commit.get(..SHORT_COMMIT).unwrap_or(&commit);
        let place = if specs.is_empty() { "the commit holds no files".to_string() } else { format!("nothing under {}", specs.join(", ")) };
        return note(format!("searched 0 files at {rev} ({short}): {place} (--path names repo-relative files or directories)"));
    }
    let (kept, too_large): (Vec<_>, Vec<_>) = files.into_iter().partition(|(_, size)| *size <= MAX_BLOB_BYTES);
    let is_cut = kept.len() > MAX_FILES;
    let kept: Vec<String> = kept.into_iter().take(MAX_FILES).map(|(path, _)| path).collect();
    let scratch = Scratch::new(ctx)?;
    let blobs = read_blobs(&top, &commit, &kept, &ctx.env);
    let mut present: HashSet<String> = HashSet::new();
    let mut unplaced: Vec<String> = Vec::new();
    for (path, bytes) in blobs {
        if scratch.write(&path, &bytes).map_err(Stop::message)? {
            present.insert(path);
        } else {
            unplaced.push(path);
        }
    }
    let folder = scratch.0.as_str();
    let hits = scan_rows(ctx, folder, Some(folder), |index| search(folder, index))?;
    let mut rows = tagged(hits, &jspath::slashed(folder), &present, rev, &commit);
    if !unplaced.is_empty() {
        rows.push(Row::note(format!("NOT read at {rev}: {} (no file name inside a folder)", unplaced.join(", "))));
    }
    if !too_large.is_empty() {
        let names: Vec<&str> = too_large.iter().take(NAMES_SHOWN).map(|(path, _)| path.as_str()).collect();
        let (plural, more) = (if too_large.len() == 1 { "" } else { "s" }, if too_large.len() > NAMES_SHOWN { ", …" } else { "" });
        let cap = MAX_BLOB_BYTES / BYTES_PER_MB;
        rows.push(Row::note(format!("NOT read at {rev}: {} file{plural} over {cap} MB ({}{more})", too_large.len(), names.join(", "))));
    }
    if is_cut {
        rows.push(Row::note(format!("STOPPED at {MAX_FILES} files at {rev}: name a directory with --path")));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_a_commit_is_never_written_outside_the_scratch_folder() {
        let env = kit_base::Env::from_process();
        let ctx = Ctx::new(env.clone(), env.temp_dir(), env.temp_dir());
        let scratch = Scratch::new(&ctx).ok().unwrap();
        let folder = scratch.0.clone();
        assert!(scratch.write("a/b.rs", b"x").unwrap() && folder.join("a/b.rs").unwrap().exists());
        for path in ["../q-rev-out.rs", "a/../../q-rev-out.rs", "/q-rev-out.rs", "//host/share/a", "."] {
            assert!(!scratch.write(path, b"x").unwrap(), "{path}");
        }
        #[cfg(windows)]
        for path in [r"..\q-rev-out.rs", r"\\host\share\a", r"C:\q-rev-out.rs", "a/NUL"] {
            assert!(!scratch.write(path, b"x").unwrap(), "{path}");
        }
        assert!(!folder.parent().unwrap().join("q-rev-out.rs").unwrap().exists());
        drop(scratch);
        assert!(!folder.exists());
    }

    #[test]
    fn a_place_carries_the_revision_after_its_path() {
        let present = HashSet::from(["a-5.rs".to_string(), "b-1".to_string()]);
        let rows = ["a-5.rs:3", "a-5.rs-4", "a-5.rs:3-6", "b-1", "c:1"].map(|loc| Row::hit(loc, "")).to_vec();
        let places: Vec<String> = tagged(rows, "S", &present, "HEAD", "0123456789").iter().map(|row| row.loc().to_string()).collect();
        assert_eq!(places, ["a-5.rs@HEAD:3", "a-5.rs@HEAD-4", "a-5.rs@HEAD:3-6", "b-1@HEAD", "c:1"]);
        assert_eq!(tagged(vec![Row::note("under S/x")], "S", &present, "HEAD", "0123456789"), [Row::note("under HEAD (01234567)/x")]);
    }
}
