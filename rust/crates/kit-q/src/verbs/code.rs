//! `q code`: the lines that hold a text or match a pattern. The trigram table only narrows the files; every hit is found in
//! the text itself, so an answer is what grep would print.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection};

use super::{by_name, default_kinds, Search, TICKET};
use crate::filter::{excluder, keep, Conditions};
use crate::flags::Flags;
use crate::index::{database_path, Index};
use crate::limits::{busy_row, deadline, stopped_row, too_costly_row};
use crate::matching::{extractor, FileHits, Matcher};
use crate::pattern::escaped;
use crate::row::Row;
use crate::{multiline, prefilter, render, Rows, Stop};

/// A file that may hold a hit; without its text it is read off the disk.
struct Candidate {
    path: String,
    body: Option<String>,
}

fn narrowed(db: &Connection, search: &Search, kinds: &[String]) -> rusqlite::Result<Vec<Candidate>> {
    let conditions = Conditions::new(search.flags, kinds);
    let expression = prefilter::expression(search.text, search.flags);
    let from = match expression {
        Some(_) => "content c JOIN files f ON f.id = c.rowid WHERE content MATCH ? AND",
        None => "files f JOIN content c ON c.rowid = f.id WHERE",
    };
    let values = expression.map(Value::from).into_iter().chain(conditions.values.iter().cloned());
    let mut query = db.prepare(&format!("SELECT f.path, c.body FROM {from} {}", conditions.text()))?;
    let rows = query.query_map(params_from_iter(values), |row| Ok(Candidate { path: row.get(0)?, body: Some(row.get(1)?) }))?;
    rows.collect()
}

fn candidates(index: &Index, search: &Search, kinds: &[String]) -> Result<Vec<Candidate>, Stop> {
    let is_dropped = excluder(search.flags);
    let all = match &index.db {
        Some(db) => narrowed(db, search, kinds).map_err(Stop::message)?,
        None => keep(&index.files, search.flags, kinds).into_iter().map(|file| Candidate { path: file.rel.clone(), body: None }).collect(),
    };
    Ok(all.into_iter().filter(|candidate| !is_dropped(&candidate.path)).collect())
}

/// The files with hits, and the note when the search ended before the last file.
fn matched(index: &Index, search: &Search, matcher: &Matcher, candidates: &[Candidate], until: Instant) -> (Vec<FileHits>, Option<Row>) {
    let on_disk: HashMap<&str, &str> = match index.db {
        Some(_) => HashMap::new(),
        None => index.files.iter().map(|file| (file.rel.as_str(), file.abs.as_str())).collect(),
    };
    let read = |candidate: &Candidate| kit_base::local_files::read(on_disk.get(candidate.path.as_str())?).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let mut found = Vec::new();
    for (at, candidate) in candidates.iter().enumerate() {
        if Instant::now() >= until {
            return (found, Some(stopped_row(&search.ctx.env, at, candidates.len(), Some(&candidate.path))));
        }
        let read = if candidate.body.is_none() { read(candidate) } else { None };
        let Some(text) = candidate.body.as_ref().or(read.as_ref()) else { continue };
        match matcher.hits_in(&candidate.path, text) {
            Ok(hits) => found.extend(hits),
            Err(_) => return (found, Some(too_costly_row(at, candidates.len(), &candidate.path))),
        }
    }
    (found, None)
}

/// The lines, as `(path, line)`, where the name searched for is defined.
fn definitions(index: &Index, search: &Search) -> Result<HashSet<(String, usize)>, Stop> {
    let is_name = !search.text.starts_with(|c: char| c.is_ascii_digit()) && search.text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let Some(db) = index.db.as_ref().filter(|_| is_name && !search.flags.regex) else { return Ok(HashSet::new()) };
    let ask = || {
        let mut query = db.prepare("SELECT f.path, s.line FROM symbols s JOIN files f ON f.id = s.file_id WHERE s.name = ? AND s.type NOT IN ('use','impl')")?;
        let rows = query.query_map([search.text], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<HashSet<_>>>()
    };
    ask().map_err(Stop::message)
}

pub fn rows(search: &Search) -> Rows {
    let (text, flags) = (search.text, search.flags);
    let Some(matcher) = Matcher::new(text, flags)? else { return Ok(vec![Row::note(format!("invalid pattern: {text}"))]) };
    let kinds = flags.kinds.clone().unwrap_or_else(default_kinds);
    let until = deadline(&search.ctx.env);
    let index = search.indexes.of(search.ctx, search.source, search.root, kinds.iter().any(|kind| kind == TICKET))?;
    let candidates = candidates(&index, search, &kinds)?;
    let (mut files, stopped) = matched(&index, search, &matcher, &candidates, until);
    let mut out: Vec<Row> = index.busy.then(|| busy_row(&database_path(search.ctx, search.root))).into_iter().chain(stopped).collect();
    if files.is_empty() {
        return if out.is_empty() { nothing_found(search, keep(&index.files, flags, &kinds).is_empty()) } else { Ok(out) };
    }
    let defined = definitions(&index, search)?;
    if !defined.is_empty() {
        for file in &mut files {
            file.plain_use = !file.hits.iter().any(|hit| defined.contains(&(file.path.clone(), hit + 1)));
        }
    }
    files.sort_by(|a, b| {
        let rank = |file: &FileHits| (file.plain_use, Reverse(file.whole), Reverse(file.hits.len()));
        rank(a).cmp(&rank(b)).then_with(|| by_name(&a.path, &b.path))
    });
    if flags.files_only || flags.count {
        let count = |hits: usize| if flags.count { hits.to_string() } else { format!("{hits} hit(s)") };
        out.extend(files.iter().map(|file| Row::hit(file.path.as_str(), count(file.hits.len()))));
    } else if matcher.is_multiline() {
        out.extend(multiline::render(&files, flags));
    } else {
        let only = if flags.only { extractor(text, flags)? } else { None };
        out.extend(render::render(&files, flags, only.as_ref()));
    }
    Ok(out)
}

/// The alternatives of a pattern typed without `--regex`: `a\|b` or `a|b`.
fn alternatives(text: &str) -> Vec<String> {
    text.replace(r"\|", "|").split('|').map(|part| kit_base::jstext::trim(part).to_string()).filter(|part| !part.is_empty()).collect()
}

/// A search without hits is tried again as the alternatives it spells, and options that keep no file are named.
fn nothing_found(search: &Search, keeps_no_file: bool) -> Rows {
    let (text, flags) = (search.text, search.flags);
    let parts = alternatives(text);
    if !flags.regex && !flags.fuzzy && parts.len() > 1 {
        let pattern = parts.iter().map(|part| escaped(part)).collect::<Vec<_>>().join("|");
        let again = rows(&Search { text: &pattern, flags: &Flags { regex: true, ..flags.clone() }, ..*search })?;
        if !again.is_empty() {
            let note = Row::note(format!("no literal \"{text}\"; matched as {} alternatives (--regex)", parts.len()));
            return Ok(std::iter::once(note).chain(again).collect());
        }
    }
    let note = || Row::note(format!("(no results: no indexed file passes {})", filters(flags)));
    Ok(keeps_no_file.then(note).into_iter().collect())
}

fn filters(flags: &Flags) -> String {
    let parts: Vec<String> = [
        flags.one_path().map(|path| format!("--path {path}")),
        flags.any_paths.as_ref().map(|paths| format!("--path {}", paths.join(" --path "))),
        flags.langs.as_ref().map(|langs| format!("--lang {}", langs.join(","))),
        flags.kinds.as_ref().map(|kinds| format!("--kind {}", kinds.join(","))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() { "the default kinds".to_string() } else { parts.join(" ") }
}
