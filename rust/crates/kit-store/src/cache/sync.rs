//! Which store files the database is behind on, and the writes that bring it level (scripts/hydrate-sync.mjs).
//!
//! A plan is made, and every changed file parsed, without the write lock. [`apply`] runs inside a write transaction and
//! looks at each planned file again: another writer may have read it since.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_base::stat_cache::mtime_ms;
use rusqlite::{params, Connection, OptionalExtension, Result};

use super::parse::{read_row, Row};
use super::schema::FRONTS;
use crate::tickets::id_utils::{is_item_path, read_id_config, stat_store_files, StoreFile};

type Stat = (f64, u64);

/// What one store's files ask of the database.
pub struct Plan {
    ai_dir: String,
    scope: String,
    changed: Vec<(StoreFile, Option<Row>)>,
    gone: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub reparsed: usize,
    pub deleted: usize,
    /// The files that are there and could not be read. They stay due.
    pub unread: Vec<String>,
}

pub fn has_work(plans: &[Plan]) -> bool {
    plans.iter().any(|plan| !plan.changed.is_empty() || !plan.gone.is_empty())
}

fn native(ai_dir: &str, rel_path: &str) -> String {
    jspath::join(Style::native(), &[ai_dir, rel_path])
}

fn scope_of(ai_dir: &str) -> String {
    read_id_config(Path::new(ai_dir)).key
}

fn is_gone(why: &io::Error) -> bool {
    matches!(why.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

fn entry_of(rel_path: &str, (mtime_ms, size): Stat) -> StoreFile {
    let (sub, file) = rel_path.rsplit_once('/').unwrap_or(("", rel_path));
    let store = sub.split('/').next().unwrap_or(sub);
    StoreFile { store: store.to_string(), sub: sub.to_string(), file: file.to_string(), rel_path: rel_path.to_string(), mtime_ms, size }
}

/// The file as it is now, None when it is gone. An error is a file that is there and gives no answer.
fn look(ai_dir: &str, rel_path: &str) -> io::Result<Option<StoreFile>> {
    match local_files::metadata(&native(ai_dir, rel_path)) {
        Ok(meta) => Ok(Some(entry_of(rel_path, (mtime_ms(&meta), meta.len())))),
        Err(why) if is_gone(&why) => Ok(None),
        Err(why) => Err(why),
    }
}

/// [`look`] for a plan: a file that gives no answer is planned unread, so that [`apply`] tries it and reports it.
fn look_ahead(ai_dir: &str, rel_path: &str) -> Option<StoreFile> {
    look(ai_dir, rel_path).unwrap_or_else(|_| Some(entry_of(rel_path, (f64::NAN, 0))))
}

fn stat_of(entry: &StoreFile) -> Stat {
    (entry.mtime_ms, entry.size)
}

fn stat_row(row: &rusqlite::Row, at: usize) -> Result<Stat> {
    let size: Option<i64> = row.get(at + 1)?;
    Ok((row.get::<_, Option<f64>>(at)?.unwrap_or(f64::NAN), size.and_then(|n| u64::try_from(n).ok()).unwrap_or(u64::MAX)))
}

fn held_file(db: &Connection, scope: &str, rel_path: &str) -> Result<Option<Stat>> {
    db.prepare_cached("SELECT mtime, size FROM source_files WHERE relpath = ?1 AND scope = ?2")?
        .query_row([rel_path, scope], |row| stat_row(row, 0))
        .optional()
}

fn has_fronts(db: &Connection) -> Result<bool> {
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'item_front')", [], |row| row.get(0))
}

fn held_front(db: &Connection, scope: &str, rel_path: &str) -> Result<Option<Stat>> {
    if !has_fronts(db)? {
        return Ok(None);
    }
    db.prepare_cached("SELECT mtime, size FROM item_front WHERE scope = ?1 AND relpath = ?2")?
        .query_row([scope, rel_path], |row| stat_row(row, 0))
        .optional()
}

fn all_held(db: &Connection, table: &str, scope: &str) -> Result<Vec<(String, Stat)>> {
    let mut statement = db.prepare(&format!("SELECT relpath, mtime, size FROM {table} WHERE scope = ?1"))?;
    let rows = statement.query_map([scope], |row| Ok((row.get(0)?, stat_row(row, 1)?)))?;
    rows.collect()
}

/// The file parsed; None when it cannot be read now, which leaves it due.
fn parsed(ai_dir: &str, entry: StoreFile, scope: &str) -> (StoreFile, Option<Row>) {
    let row = read_row(ai_dir, &entry, scope).ok();
    (entry, row)
}

/// Every file of every store held against the database. Only a store's own scope enters its comparison.
pub fn plan_all(db: &Connection, ai_dirs: &[String]) -> Result<Vec<Plan>> {
    ai_dirs
        .iter()
        .map(|ai_dir| {
            let scope = scope_of(ai_dir);
            let on_disk = stat_store_files(Path::new(ai_dir));
            let present: HashSet<&str> = on_disk.iter().map(|entry| entry.rel_path.as_str()).collect();
            let stored = all_held(db, "source_files", &scope)?;
            let gone = stored.iter().map(|(rel_path, _)| rel_path).filter(|rel_path| !present.contains(rel_path.as_str())).cloned().collect();
            let stored: HashMap<String, Stat> = stored.into_iter().collect();
            let behind = on_disk.into_iter().filter(|entry| stored.get(&entry.rel_path) != Some(&stat_of(entry)));
            let changed = behind.map(|entry| parsed(ai_dir, entry, &scope)).collect();
            Ok(Plan { ai_dir: ai_dir.clone(), scope, changed, gone })
        })
        .collect()
}

/// The same for named files only. A path outside every store, or no item file, is ignored.
pub fn plan_files(db: &Connection, ai_dirs: &[String], files: &[String], cwd: &str) -> Result<Vec<Plan>> {
    let style = Style::native();
    let fold = |path: &str| if cfg!(windows) { path.to_lowercase() } else { path.to_string() };
    let mut plans = Vec::new();
    for ai_dir in ai_dirs {
        let scope = scope_of(ai_dir);
        let base = format!("{}{}", jspath::resolve(style, cwd, &[ai_dir]), style.sep());
        let (mut changed, mut gone) = (Vec::new(), Vec::new());
        for file in files {
            let full = jspath::resolve(style, cwd, &[file]);
            if !fold(&full).starts_with(&fold(&base)) {
                continue;
            }
            let Some(rel_path) = full.get(base.len()..).map(|rest| rest.replace(style.sep(), "/")).filter(|rest| is_item_path(rest)) else {
                continue;
            };
            let held = held_file(db, &scope, &rel_path)?;
            match look_ahead(ai_dir, &rel_path) {
                None if held.is_some() => gone.push(rel_path),
                None => {}
                Some(now) => {
                    let stat = Some(stat_of(&now));
                    if held != stat || held_front(db, &scope, &rel_path)? != stat {
                        changed.push(parsed(ai_dir, now, &scope));
                    }
                }
            }
        }
        plans.push(Plan { ai_dir: ai_dir.clone(), scope, changed, gone });
    }
    Ok(plans)
}

/// The files read without their frontmatter, by an older kit version sharing the database, in plans of `size` files.
/// `each` gets one plan at a time, so every group is parsed only when its turn comes.
pub fn plan_fronts(db: &Connection, ai_dirs: &[String], size: usize, mut each: impl FnMut(&[Plan]) -> Result<()>) -> Result<()> {
    for ai_dir in ai_dirs {
        let scope = scope_of(ai_dir);
        let fronts: HashMap<String, Stat> = if has_fronts(db)? { all_held(db, "item_front", &scope)?.into_iter().collect() } else { HashMap::new() };
        let files = all_held(db, "source_files", &scope)?;
        let present: HashSet<&str> = files.iter().map(|(rel_path, _)| rel_path.as_str()).collect();
        let gone: Vec<String> = fronts.keys().filter(|rel_path| !present.contains(rel_path.as_str())).cloned().collect();
        if !gone.is_empty() {
            each(&[Plan { ai_dir: ai_dir.clone(), scope: scope.clone(), changed: Vec::new(), gone }])?;
        }
        let behind: Vec<&String> = files.iter().filter(|(rel_path, stat)| fronts.get(rel_path) != Some(stat)).map(|(rel_path, _)| rel_path).collect();
        for group in behind.chunks(size) {
            let changed = group.iter().filter_map(|rel_path| look_ahead(ai_dir, rel_path)).map(|entry| parsed(ai_dir, entry, &scope)).collect();
            each(&[Plan { ai_dir: ai_dir.clone(), scope: scope.clone(), changed, gone: Vec::new() }])?;
        }
    }
    Ok(())
}

fn optional(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

fn insert_links(db: &Connection, row: &Row) -> Result<()> {
    let mut statement = db.prepare_cached("INSERT INTO links (from_id, rel, to_id) VALUES (?1,?2,?3)")?;
    for (rel, to) in &row.links {
        statement.execute(params![row.id, rel, to])?;
    }
    Ok(())
}

fn insert_item(db: &Connection, row: &Row) -> Result<()> {
    db.prepare_cached("INSERT INTO items_fts (id, title, body) VALUES (?1,?2,?3)")?.execute(params![row.id, row.title, row.body])?;
    let text = db.last_insert_rowid();
    let length = i64::try_from(row.body.encode_utf16().count()).unwrap_or(i64::MAX);
    db.prepare_cached(
        "INSERT INTO items (id, scope, store, type, status, priority, title, summary, body_len, parent, milestone, num, archived, file, fts_rowid)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
    )?
    .execute(params![
        row.id,
        row.scope,
        row.store,
        row.kind,
        row.status,
        row.priority,
        row.title,
        optional(&row.summary),
        length,
        optional(&row.parent),
        optional(&row.milestone),
        row.num,
        row.archived,
        row.file,
        text
    ])?;
    for alias in &row.aka {
        db.prepare_cached("INSERT INTO aka (item_id, alias) VALUES (?1,?2)")?.execute(params![row.id, alias])?;
    }
    insert_links(db, row)?;
    insert_artifacts(db, row)?;
    let mut statement = db.prepare_cached("INSERT INTO history (item_id, ts, event, detail) VALUES (?1,?2,?3,?4)")?;
    for event in &row.history {
        statement.execute(params![row.id, event.ts, event.event, event.detail])?;
    }
    Ok(())
}

/// An item that produces a document is an artifact, once for each item it informs.
fn insert_artifacts(db: &Connection, row: &Row) -> Result<()> {
    if row.produced_by.is_empty() && row.informs.is_empty() {
        return Ok(());
    }
    let producer = optional(&row.produced_by).unwrap_or(&row.id);
    let informed: Vec<Option<&String>> = if row.informs.is_empty() { vec![None] } else { row.informs.iter().map(Some).collect() };
    let mut statement = db.prepare_cached("INSERT INTO artifacts (path, produced_by, informs) VALUES (?1,?2,?3)")?;
    for informs in informed {
        statement.execute(params![row.file, producer, informs])?;
    }
    Ok(())
}

/// What an older kit version left out of an item it read. Two files may claim one id: only the one held is written.
fn refresh_links(db: &Connection, row: &Row) -> Result<()> {
    if !db.prepare_cached("SELECT 1 FROM items WHERE id = ?1 AND file = ?2 AND scope = ?3")?.exists([&row.id, &row.file, &row.scope])? {
        return Ok(());
    }
    db.prepare_cached("DELETE FROM links WHERE from_id = ?1")?.execute([&row.id])?;
    insert_links(db, row)
}

/// An id is one row for the whole database. A store writes it when no other store holds it, or when the id carries the
/// store's own key: that store is then its owner.
fn may_hold(db: &Connection, scope: &str, id: &str) -> Result<bool> {
    let holder: Option<String> = db.prepare_cached("SELECT scope FROM items WHERE id = ?1")?.query_row([id], |row| row.get(0)).optional()?;
    let is_owner = id.split_once('-').is_some_and(|(key, _)| key == scope);
    Ok(is_owner || holder.is_none_or(|holder| holder == scope))
}

/// Drops the item and all that hangs on it. The caller has asked [`may_hold`], or found the item in its own scope.
fn delete_item(db: &Connection, id: &str) -> Result<()> {
    for sql in [
        "DELETE FROM artifacts WHERE produced_by = ?1 AND path = (SELECT file FROM items WHERE id = ?1)",
        "DELETE FROM items_fts WHERE rowid = (SELECT fts_rowid FROM items WHERE id = ?1)",
        "DELETE FROM items WHERE id = ?1",
        "DELETE FROM aka WHERE item_id = ?1",
        "DELETE FROM links WHERE from_id = ?1",
        "DELETE FROM history WHERE item_id = ?1",
    ] {
        db.prepare_cached(sql)?.execute([id])?;
    }
    Ok(())
}

/// Gives the ids the file held.
fn delete_file(db: &Connection, scope: &str, rel_path: &str) -> Result<Vec<String>> {
    let ids: Vec<String> = db
        .prepare_cached("SELECT id FROM items WHERE file = ?1 AND scope = ?2")?
        .query_map([rel_path, scope], |row| row.get(0))?
        .collect::<Result<_>>()?;
    for id in &ids {
        delete_item(db, id)?;
    }
    Ok(ids)
}

/// Two files may claim one id, and the one read last holds it. Once that one is gone, the other gets its item back.
fn give_back(db: &Connection, plan: &Plan, ids: &[String], counts: &mut Counts) -> Result<()> {
    for id in ids {
        if db.prepare_cached("SELECT 1 FROM items WHERE id = ?1")?.exists([id])? {
            continue;
        }
        let claiming: Vec<String> = db
            .prepare_cached("SELECT relpath FROM item_front WHERE scope = ?1 AND json_extract(fields, '$.id') = ?2 ORDER BY relpath")?
            .query_map([&plan.scope, id], |row| row.get(0))?
            .collect::<Result<_>>()?;
        let mut is_given = false;
        for rel_path in &claiming {
            let read = look(&plan.ai_dir, rel_path).and_then(|now| now.map_or(Ok(None), |now| row_now(plan, &now, None, &now)));
            match read {
                Ok(Some(row)) if row.id == *id => {
                    insert_item(db, &row)?;
                    is_given = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => {
                    forget(db, &plan.scope, rel_path)?;
                    counts.unread.push(native(&plan.ai_dir, rel_path));
                }
            }
        }
        if !is_given {
            // A file of another store that was refused the id is due again, so the next full comparison lets it in.
            db.prepare_cached(
                "DELETE FROM source_files WHERE (relpath, scope) IN (SELECT relpath, scope FROM item_front WHERE scope <> ?1 AND json_extract(fields, '$.id') = ?2)",
            )?
            .execute([&plan.scope, id])?;
        }
    }
    Ok(())
}

/// Makes a file due: the next comparison reads it.
fn forget(db: &Connection, scope: &str, rel_path: &str) -> Result<()> {
    db.prepare_cached("DELETE FROM source_files WHERE relpath = ?1 AND scope = ?2")?.execute([rel_path, scope])?;
    Ok(())
}

fn write_front(db: &Connection, scope: &str, now: &StoreFile, fields: &str) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO item_front (relpath, scope, mtime, size, fields) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(scope, relpath) DO UPDATE SET mtime=excluded.mtime, size=excluded.size, fields=excluded.fields",
    )?
    .execute(params![now.rel_path, scope, now.mtime_ms, now.size as i64, fields])?;
    Ok(())
}

/// The file's row as it is now: the planned one while the file is the one it was read from, else read afresh. None when
/// the file is gone.
fn row_now<'a>(plan: &Plan, entry: &StoreFile, planned: Option<&'a Row>, now: &StoreFile) -> io::Result<Option<Cow<'a, Row>>> {
    if let Some(row) = planned.filter(|_| stat_of(entry) == stat_of(now)) {
        return Ok(Some(Cow::Borrowed(row)));
    }
    match read_row(&plan.ai_dir, now, &plan.scope) {
        Ok(row) => Ok(Some(Cow::Owned(row))),
        Err(why) if is_gone(&why) => Ok(None),
        Err(why) => Err(why),
    }
}

/// Brings one changed file in, unless another writer has done so since the plan or the file is gone.
fn read_in(db: &Connection, plan: &Plan, entry: &StoreFile, planned: Option<&Row>, counts: &mut Counts) -> Result<()> {
    let rel_path = &entry.rel_path;
    let now = match look(&plan.ai_dir, rel_path) {
        Ok(Some(now)) => now,
        Ok(None) => return Ok(()),
        Err(_) => return Ok(counts.unread.push(native(&plan.ai_dir, rel_path))),
    };
    let held = held_file(db, &plan.scope, rel_path)?;
    let is_held = held == Some(stat_of(&now));
    if is_held && held_front(db, &plan.scope, rel_path)? == held {
        return Ok(());
    }
    let row = match row_now(plan, entry, planned, &now) {
        Ok(Some(row)) => row,
        Ok(None) => return Ok(()),
        Err(_) => return Ok(counts.unread.push(native(&plan.ai_dir, rel_path))),
    };
    write_front(db, &plan.scope, &now, &row.front)?;
    counts.reparsed += 1;
    if is_held {
        return refresh_links(db, &row);
    }
    let left = if held.is_some() { delete_file(db, &plan.scope, rel_path)? } else { Vec::new() };
    if may_hold(db, &plan.scope, &row.id)? {
        delete_item(db, &row.id)?;
        insert_item(db, &row)?;
    }
    give_back(db, plan, &left, counts)?;
    db.prepare_cached(
        "INSERT INTO source_files (relpath, scope, mtime, size) VALUES (?1,?2,?3,?4)
         ON CONFLICT(relpath, scope) DO UPDATE SET mtime=excluded.mtime, size=excluded.size",
    )?
    .execute(params![rel_path, plan.scope, now.mtime_ms, now.size as i64])?;
    Ok(())
}

/// Drops what is held of a file that is gone.
fn take_out(db: &Connection, plan: &Plan, rel_path: &str, counts: &mut Counts) -> Result<()> {
    match look(&plan.ai_dir, rel_path) {
        Ok(None) => {}
        Ok(Some(_)) => return Ok(()),
        Err(_) => return Ok(counts.unread.push(native(&plan.ai_dir, rel_path))),
    }
    db.prepare_cached("DELETE FROM item_front WHERE scope = ?1 AND relpath = ?2")?.execute([&plan.scope, rel_path])?;
    if held_file(db, &plan.scope, rel_path)?.is_none() {
        return Ok(());
    }
    let left = delete_file(db, &plan.scope, rel_path)?;
    give_back(db, plan, &left, counts)?;
    forget(db, &plan.scope, rel_path)?;
    counts.deleted += 1;
    Ok(())
}

/// Writes the plans. Call inside a write transaction. What could be read is written though other files could not.
pub fn apply(db: &Connection, plans: &[Plan]) -> Result<Counts> {
    db.execute_batch(FRONTS)?;
    let mut counts = Counts::default();
    for plan in plans {
        for (entry, row) in &plan.changed {
            read_in(db, plan, entry, row.as_ref(), &mut counts)?;
        }
        for rel_path in &plan.gone {
            take_out(db, plan, rel_path, &mut counts)?;
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests;
