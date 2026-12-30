//! What an answer without hits says of what was not searched, so "no results" never hides a file no search read
//! (scripts/q-code-paths.mjs, scripts/q-left-out.mjs, scripts/code-index-query.mjs).

use std::collections::HashSet;

use kit_base::{jspath, local_files};
use kit_store::tickets::js_text::locale_compare;

use crate::ctx::{is_absolute, Ctx};
use crate::filter::is_glob;
use crate::flags::Flags;
use crate::index::source::{left_out, File};
use crate::row::Row;
use crate::text::units;

const SUGGESTIONS: usize = 3;
const TYPES_SHOWN: usize = 6;
const TOO_LARGE_SHOWN: usize = 3;
/// The options that name another tree than the caller's repo.
const ELSEWHERE: [&str; 3] = ["--dir", "--repo", "--project"];

const NO_HITS: &str = "No hits: try --regex (a|b alternation) or -i, a wider --path, -C 2 for context lines; work items are `q fts <terms> [--any]`, one item `q show <id>`. Never grep.";
const OUTSIDE: &str = "NOT searched: gitignored build directories and trees outside the repo are not indexed; search one with --dir <path> or an absolute --path <dir> (q scans it on demand), never grep";

pub fn no_hits() -> Row {
    Row::note(NO_HITS)
}

fn names_another_tree(args: &[String]) -> bool {
    args.iter().any(|arg| ELSEWHERE.contains(&arg.as_str()) || is_absolute(arg))
}

pub fn outside_index(args: &[String]) -> Option<Row> {
    (!names_another_tree(args)).then(|| Row::note(OUTSIDE))
}

/// Up to `shown` names, with a mark when there are more.
fn some<T>(all: &[T], shown: usize, name: impl Fn(&T) -> String) -> String {
    let names: Vec<String> = all.iter().take(shown).map(name).collect();
    format!("{}{}", names.join(", "), if all.len() > shown { ", …" } else { "" })
}

/// The text file types the index does not read and the files over its size cap.
pub fn not_indexed(ctx: &Ctx, args: &[String], root: &str) -> Option<Row> {
    if names_another_tree(args) {
        return None;
    }
    let (types, too_large) = left_out(ctx, root);
    let mut parts = Vec::new();
    if !types.is_empty() {
        parts.push(format!("text files the index skips: {}", some(&types, TYPES_SHOWN, |(extension, count)| format!("{extension} ({count})"))));
    }
    if !too_large.is_empty() {
        parts.push(format!("files over the size cap: {} ({})", too_large.len(), some(&too_large, TOO_LARGE_SHOWN, String::clone)));
    }
    (!parts.is_empty()).then(|| Row::note(format!("NOT searched: {}; search one with --path <file> (q reads it on demand)", parts.join("; "))))
}

/// The framework submodules the repo declares that are absent or empty here.
pub fn unchecked_frameworks(ctx: &Ctx, root: &str) -> Option<Row> {
    let is_empty = |dir: &str| local_files::entries(dir).map_or(true, |mut entries| entries.next().is_none());
    let names: Vec<String> =
        ctx.frameworks(root).into_iter().filter(|framework| is_empty(&framework.dir)).map(|framework| format!("{} ({})", framework.name, framework.path)).collect();
    let text = || {
        let names = names.join(", ");
        format!("NOT searched: framework submodule {names} is not checked out here, so \"no results\" proves nothing about it (git submodule update --init)")
    };
    (!names.is_empty()).then(|| Row::note(text()))
}

/// `--path a b` searched for the text `b` although it names a path here.
pub fn stray_path(ctx: &Ctx, flags: &Flags, root: &str) -> Option<Row> {
    let word = flags.path_next.as_ref().filter(|word| !word.is_empty() && ctx.local(root, word).is_ok_and(|place| place.exists()))?;
    let last = flags.paths.last()?;
    Some(Row::note(format!(
        "q: '{word}' follows --path {last} and was searched for as text; it also names a path here. To search several paths repeat the flag: \
         --path {last} --path {word}"
    )))
}

pub fn holds(files: &[File], path: &str) -> bool {
    files.iter().any(|file| file.rel.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

/// The indexed folders and files that end in `path`.
fn ending_in(files: &[File], path: &str) -> Vec<String> {
    let inner = format!("/{path}/");
    let end = format!("/{path}");
    let place = |file: &File| match file.rel.find(&inner) {
        Some(at) => Some(file.rel[..at + end.len()].to_string()),
        None => file.rel.ends_with(&end).then(|| file.rel.clone()),
    };
    let mut found: Vec<String> = files.iter().filter_map(place).collect::<HashSet<_>>().into_iter().collect();
    found.sort_by(|a, b| units(a).cmp(&units(b)).then_with(|| locale_compare(a, b)));
    found
}

/// For each `--path` that names no indexed file: where it was looked for, and the indexed paths that end in it.
pub fn unmatched_paths(files: &[File], flags: &Flags, root: &str) -> Vec<Row> {
    let row = |path: &str| {
        let near: Vec<String> = ending_in(files, path).iter().take(SUGGESTIONS).map(|near| format!("--path {near}")).collect();
        let mean = if near.is_empty() { String::new() } else { format!(" did you mean {}?", near.join(" or ")) };
        let root = jspath::slashed(root);
        Row::note(format!("q: --path {path} matches no indexed file under {root} (--path is relative to the repo root, not the cwd).{mean}"))
    };
    literal_paths(flags).into_iter().filter(|path| !holds(files, path)).map(row).collect()
}

/// The `--path` values that are no glob, without their trailing slashes.
pub fn literal_paths(flags: &Flags) -> Vec<&str> {
    let named = flags.any_paths.as_deref().unwrap_or_default().iter().map(String::as_str).chain(flags.one_path());
    named.map(|path| path.trim_end_matches('/')).filter(|path| !path.is_empty() && !is_glob(path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> Vec<File> {
        paths.iter().map(|path| File { rel: path.to_string(), ..File::default() }).collect()
    }

    #[test]
    fn a_path_typed_from_a_subfolder_is_answered_with_the_full_one() {
        let files = files(&["sub/crates/x/a.rs", "sub/crates/x/b.rs", "other/crates/x", "crates/y"]);
        let flags = Flags { path: Some("crates/x/".into()), ..Flags::new() };
        let text = "q: --path crates/x matches no indexed file under D:/r (--path is relative to the repo root, not the cwd). did you mean --path sub/crates/x or --path other/crates/x?";
        assert_eq!(unmatched_paths(&files, &flags, "D:\\r"), [Row::note(text)]);
        assert_eq!(unmatched_paths(&files, &Flags { path: Some("crates".into()), ..Flags::new() }, "D:\\r"), []);
    }
}
