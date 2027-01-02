//! Writes the resume anchor `.ai/SESSION.md` (scripts/t-session.mjs). It never deletes existing content, and every
//! write first copies the previous file to `.ai/.session-backups/`. Errors carry the JavaScript's message text.

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};

use crate::js::{iso_string, pattern};
use crate::registry::{read_registry, registry_path};
use crate::store_writes::{append_as_verb, write_as_verb};
use crate::tickets::anchor_guard::{assert_safe_anchor, assert_safe_backup_folder, lexists};
use crate::unbounded::unbounded_ai_dir;

const KEEP_BACKUPS: usize = 20;

pub struct WriteOptions {
    pub append: bool,
    pub replace: bool,
    pub from_file: bool,
    pub now_ms: i64,
    /// False skips the copy of the previous anchor.
    pub backup: bool,
}

#[derive(Clone, Debug)]
pub struct Written {
    pub path: String,
    pub lines: usize,
    pub backup: Option<String>,
    /// The old entries this write moved to `.ai/SESSION-ARCHIVE.md`.
    pub moved: usize,
}

#[derive(Clone, Debug)]
pub struct Edited {
    pub path: String,
    pub changed: usize,
    pub backup: Option<String>,
}

pub enum Edit<'a> {
    Fix { old: &'a str, new: &'a str },
    Drop(&'a str),
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn said(error: std::io::Error) -> String {
    error.to_string()
}

fn text_of(path: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&fs::read(path).map_err(said)?).into_owned())
}

fn guard(root: &str, env: &Env) -> Result<(), String> {
    let registry_file = registry_path(env);
    assert_safe_anchor(root, &read_registry(&registry_file), &registry_file, Some(&unbounded_ai_dir(env, root)))
}

fn backup(dir: &str, path: &str, now_ms: i64) -> Result<Option<String>, String> {
    if !Path::new(path).exists() {
        return Ok(None);
    }
    let folder = join(&[dir, ".session-backups"]);
    assert_safe_backup_folder(dir, &folder)?;
    fs::create_dir_all(&folder).map_err(said)?;
    fs::write(join(&[&folder, ".gitignore"]), "*\n").map_err(said)?;
    let base = format!("SESSION-{}", iso_string(now_ms).replace([':', '.'], "-"));
    let mut file = join(&[&folder, &format!("{base}.md")]);
    let mut n = 1;
    while lexists(&file) {
        file = join(&[&folder, &format!("{base}-{n}.md")]);
        n += 1;
    }
    fs::copy(path, &file).map_err(said)?;
    let mut all: Vec<String> = fs::read_dir(&folder)
        .map_err(said)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| pattern!(r"^SESSION-.*\.md\z").is_match(f))
        .collect();
    all.sort_by(|a, b| jstext::cmp_utf16(a, b));
    for name in all.iter().take(all.len().saturating_sub(KEEP_BACKUPS)) {
        match fs::remove_file(join(&[&folder, name])) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(said(error)),
            _ => {}
        }
    }
    Ok(Some(file))
}

fn stamp(now_ms: i64) -> String {
    iso_string(now_ms).chars().take(16).map(|c| if c == 'T' { ' ' } else { c }).collect()
}

/// The first `Updated:` line with this time in place of its own; what follows its first `|` stays.
fn renew_updated(text: &str, now_ms: i64) -> String {
    let mut rows: Vec<String> = text.split('\n').map(str::to_string).collect();
    if let Some(row) = rows.iter_mut().find(|row| row.starts_with("Updated:")) {
        let tail = row.find('|').map_or_else(String::new, |at| format!(" {}", &row[at..]));
        let end = if row.ends_with('\r') && tail.is_empty() { "\r" } else { "" };
        *row = format!("Updated: {}{tail}{end}", stamp(now_ms));
    }
    rows.join("\n")
}

fn dated_line(body: &str, now_ms: i64) -> String {
    let stamp = stamp(now_ms);
    body.split('\n')
        .enumerate()
        .map(|(i, line)| if i == 0 { format!("- [{stamp}] {line}") } else { format!("  {line}") })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `line` straight below the first `##` heading, else the first `#` title, else at the top.
fn insert_under_top(existing: &str, line: &str) -> String {
    let rows: Vec<&str> = existing.split('\n').collect();
    let heading = rows.iter().position(|r| pattern!(r"^##\s").is_match(r));
    let Some(at) = heading.or_else(|| rows.iter().position(|r| pattern!(r"^#\s").is_match(r))) else {
        return [&[line, ""], rows.as_slice()].concat().join("\n");
    };
    let mut head = rows[..=at].to_vec();
    let mut rest = &rows[at + 1..];
    match rest.first() {
        Some(first) if jstext::trim(first).is_empty() => {
            head.push(first);
            rest = &rest[1..];
        }
        _ => head.push(""),
    }
    head.push(line);
    if rest.first().is_some_and(|r| !jstext::trim(r).is_empty() && !r.starts_with("- ")) {
        head.push("");
    }
    head.extend_from_slice(rest);
    head.join("\n")
}

pub fn write_session(root: &str, text: &str, options: &WriteOptions, env: &Env) -> Result<Written, String> {
    let body = text.trim_end_matches(jstext::is_space);
    if jstext::trim(body).is_empty() {
        return Err("t session: non-empty \"<text>\" (or --file <path>) is required".to_string());
    }
    if options.replace && !options.from_file {
        return Err("t session: --replace replaces the whole anchor and needs a complete draft: t session --replace --file <path>".to_string());
    }
    let dir = join(&[root, ".ai"]);
    guard(root, env)?;
    fs::create_dir_all(&dir).map_err(said)?;
    let path = join(&[&dir, "SESSION.md"]);
    let saved = if options.backup { backup(&dir, &path, options.now_ms)? } else { None };
    let now_ms = options.now_ms;
    let write = |text: &str| write_as_verb(env, &path, text, now_ms).map_err(said);
    let mut moved = 0;
    if options.replace {
        write(&format!("{body}\n"))?;
    } else if !Path::new(&path).exists() {
        write(&format!("# SESSION\n\n{}\n", dated_line(body, now_ms)))?;
    } else if options.append {
        append_as_verb(env, &path, &format!("\n{body}\n"), now_ms).map_err(said)?;
    } else {
        write(&renew_updated(&insert_under_top(&text_of(&path)?, &dated_line(body, now_ms)), now_ms))?;
        moved = archive::roll(env, &dir, &path, now_ms).map_err(said)?;
    }
    Ok(Written { path, lines: body.split('\n').count(), backup: saved, moved })
}

/// Every entry whose first line holds `needle` goes, with its indented continuation lines.
fn drop_entries(text: &str, needle: &str) -> (String, usize) {
    let mut kept = Vec::new();
    let mut dropped = 0;
    let mut skipping = false;
    for line in text.split('\n') {
        if skipping && pattern!(r"^\s+\S").is_match(line) {
            continue;
        }
        skipping = !pattern!(r"^\s").is_match(line) && line.contains(needle);
        if skipping {
            dropped += 1;
        } else {
            kept.push(line);
        }
    }
    (kept.join("\n"), dropped)
}

pub fn edit_session(root: &str, edit: &Edit, all: bool, now_ms: i64, env: &Env) -> Result<Edited, String> {
    let dir = join(&[root, ".ai"]);
    let path = join(&[&dir, "SESSION.md"]);
    guard(root, env)?;
    if !Path::new(&path).exists() {
        return Err("t session: there is no .ai/SESSION.md to edit".to_string());
    }
    let current = text_of(&path)?;
    let (next, changed) = match *edit {
        Edit::Fix { old, new } => {
            if old.is_empty() {
                return Err("t session --fix: <old> must be non-empty".to_string());
            }
            let count = current.matches(old).count();
            if if all { count < 1 } else { count != 1 } {
                let must = if all { "at least once" } else { "exactly once (quote more of the line, or add --all to replace every occurrence)" };
                return Err(format!("t session --fix: \"{old}\" occurs {count} times in SESSION.md; it must occur {must}"));
            }
            (current.replace(old, new), count)
        }
        Edit::Drop(needle) => {
            if needle.is_empty() {
                return Err("t session --drop: <text> must be non-empty".to_string());
            }
            let (text, dropped) = drop_entries(&current, needle);
            if dropped == 0 {
                return Err(format!("t session --drop: no entry in SESSION.md holds \"{needle}\""));
            }
            (text, dropped)
        }
    };
    let saved = backup(&dir, &path, now_ms)?;
    write_as_verb(env, &path, &next, now_ms).map_err(said)?;
    Ok(Edited { path, changed, backup: saved })
}

mod archive;
pub mod decision_note;
#[cfg(test)]
mod tests;
