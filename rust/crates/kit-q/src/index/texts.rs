//! The texts of the files as the search index holds them. A checkout can be on a spinning disk, where opening thousands of
//! files takes a minute; the index is one file in the user's own folder.

use std::fs::Metadata;
use std::sync::{Mutex, PoisonError};

use kit_base::stat_cache::mtime_ms;
use kit_base::{local_files, Env};
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::roots::{cache_dir, canonical, index_key};
use super::store::{meta, ROOT_KEY};
use crate::ctx::join;

/// The index of one repo, as it stood when it was opened. It is only read, and never brought level.
pub struct Texts {
    db: Mutex<Connection>,
}

impl Texts {
    /// `None` for a repo that has no index.
    pub fn of(root: &str, env: &Env) -> Option<Texts> {
        let path = join(&[&cache_dir(env), &format!("{}.db", index_key(root))]);
        local_files::metadata(&path).ok()?;
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
        // One transaction sees one state: a writer may give the number of a file it drops to another.
        db.execute_batch("BEGIN").ok()?;
        // Two folders can have one key.
        let is_its_own = meta(&db, ROOT_KEY).ok()?.is_some_and(|of| canonical(&of) == canonical(root));
        is_its_own.then(|| Texts { db: Mutex::new(db) })
    }

    /// The text of the file at `rel`, when the index read it at the time and size that `now` tells.
    pub fn get(&self, rel: &str, now: &Metadata) -> Option<String> {
        let db = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        let mut file = db.prepare_cached("SELECT id, mtime, size FROM files WHERE path = ?").ok()?;
        let (id, mtime, size): (i64, f64, u64) = file.query_row([rel], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional().ok()??;
        if mtime != mtime_ms(now) || size != now.len() {
            return None;
        }
        let mut text = db.prepare_cached("SELECT body FROM content WHERE rowid = ?").ok()?;
        text.query_row([id], |row| row.get(0)).ok()
    }
}
