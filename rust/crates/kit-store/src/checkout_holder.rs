//! Which session holds a checkout with a live writer, and which files each writer has claimed
//! (hooks/lib/checkout-holder.mjs). The registry is machine-wide and keyed by checkout path; entries keep every key of
//! their JSON file. Writes are best-effort, each moved over the old file whole; claim records are rewritten one at a time.

use std::fs::{self, File, TryLockError};
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use crate::folder_names::names_in;

mod given_back;

pub const HOLDER_WINDOW_MS: i64 = 15 * 60 * 1000;
const PRUNE_AFTER_MS: i64 = 24 * 60 * 60 * 1000;
const HASH_CHARS: usize = 16;
const MAX_REFUSED: usize = 200;
const AGENT_CLAIM_WINDOW_MS: i64 = 2 * 60 * 60 * 1000;
const MAX_CLAIMS: usize = 500;
const MIN_AGENT_PREFIX: usize = 8;
const CLAIMS_DIR: &str = "_claims";
const WRITES_DIR: &str = "_writes";
/// The folders of the registry that are no checkout's.
const OTHER_DIRS: [&str; 2] = [CLAIMS_DIR, WRITES_DIR];
/// How long a claim waits for its turn, which one rewrite of a small file holds.
const TURN_WAIT: Duration = Duration::from_secs(1);
const TURN_RETRY: Duration = Duration::from_millis(1);

pub type Entry = Map<String, Value>;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// `CLAUDE_KIT_HOLDERS_DIR`, else `<home>/.claude/claude-kit-holders`.
pub fn holders_dir(env: &Env) -> String {
    match env.non_empty("CLAUDE_KIT_HOLDERS_DIR") {
        Some(dir) => dir.to_string(),
        None => join(&[&env.home_dir(), ".claude", "claude-kit-holders"]),
    }
}

fn tree_hash(tree: &str) -> String {
    let norm = tree.replace('\\', "/");
    let digest = Sha1::digest(norm.trim_end_matches('/').to_lowercase().as_bytes());
    let mut hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    hex.truncate(HASH_CHARS);
    hex
}

/// `replace(/[^\w.-]/g, '_')`: one `_` per UTF-16 unit of a character it does not keep.
fn file_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
        } else {
            out.extend(std::iter::repeat_n('_', c.len_utf16()));
        }
    }
    format!("{out}.json")
}

/// The leading value of an entry's text. Two plain writes that met leave the later, shorter entry whole with the tail
/// of the longer one after it.
fn leading_value(bytes: &[u8]) -> std::io::Result<Value> {
    let text = String::from_utf8_lossy(bytes);
    let first = serde_json::Deserializer::from_str(&text).into_iter::<Value>().next();
    Ok(first.ok_or_else(|| Error::new(ErrorKind::UnexpectedEof, "an empty entry"))??)
}

/// An absent file and a `null` or non-object body are no entry. With `strict`, a file that is there but cannot be read
/// or parsed is an error: a writer the caller cannot see is no proof that none is live.
fn read_entry_checked(file: &str, strict: bool) -> std::io::Result<Option<Entry>> {
    let parsed = fs::read(file).and_then(|bytes| leading_value(&bytes));
    match parsed {
        Ok(Value::Object(map)) => Ok(Some(map)),
        Ok(_) => Ok(None),
        Err(e) if strict && e.kind() != ErrorKind::NotFound => Err(e),
        Err(_) => Ok(None),
    }
}

fn read_entry(file: &str) -> Option<Entry> {
    read_entry_checked(file, false).ok().flatten()
}

const REREADS: u32 = 3;
const REREAD_PAUSE: std::time::Duration = std::time::Duration::from_millis(5);

/// The entry of a file that may be caught half-written: such a file is read again, and is an error when it stays so.
fn settled_entry(file: &str) -> std::io::Result<Option<Entry>> {
    for _ in 0..REREADS {
        if let Ok(entry) = read_entry_checked(file, true) {
            return Ok(entry);
        }
        std::thread::sleep(REREAD_PAUSE);
    }
    read_entry_checked(file, true)
}

/// The entry a write is about to replace. One that stays unreadable is replaced, which heals it.
fn previous_entry(file: &str) -> Option<Entry> {
    settled_entry(file).ok().flatten()
}

/// The entry of a writer that may be live. With `strict`, one that cannot be read is an error, unless its writer has been
/// silent for longer than any claim stands.
fn entry_of(file: &str, strict: bool, now_ms: i64) -> std::io::Result<Option<Entry>> {
    if !strict {
        return Ok(read_entry(file));
    }
    settled_entry(file).or_else(|error| {
        let written = fs::metadata(file).and_then(|meta| meta.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let is_past = written.is_some_and(|at| at.as_millis() + (AGENT_CLAIM_WINDOW_MS as u128) < now_ms as u128);
        if is_past { Ok(None) } else { Err(Error::new(error.kind(), format!("{file}: {error}"))) }
    })
}

fn list(dir: &str) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

fn each_file(dir: &str, mut visit: impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    for name in list(dir)? {
        visit(&join(&[dir, &name]))?;
    }
    Ok(())
}

/// `rmSync(file, { force: true })`.
fn remove(file: &str) -> std::io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `prev?.[key] || other` for a text field.
fn or_text(first: &str, prev: Option<&Entry>, key: &str) -> Value {
    if !first.is_empty() {
        return first.into();
    }
    prev.and_then(|p| p.get(key)).filter(|v| v.as_str() != Some("") && !v.is_null() && **v != Value::Bool(false)).cloned().unwrap_or_else(|| "".into())
}

fn strings(entry: &Entry, key: &str) -> Vec<Value> {
    entry.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn object(entry: &Entry, key: &str) -> Map<String, Value> {
    entry.get(key).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// `now - entry.beatAt`, with JavaScript's coercion: a missing stamp is NaN (neither live nor pruned), `null` is zero.
fn age(now_ms: i64, entry: &Entry) -> f64 {
    let beat = match entry.get("beatAt") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    };
    now_ms as f64 - beat
}

fn text<'a>(entry: &'a Entry, key: &str) -> &'a str {
    entry.get(key).and_then(Value::as_str).unwrap_or("")
}

/// One beat of a session's hold on a checkout; an empty text field keeps the previous value.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat<'a> {
    pub tree: &'a str,
    pub session: &'a str,
    pub label: &'a str,
    pub agent: &'a str,
    pub origin: &'a str,
    /// A path whose earlier refusal this edit clears.
    pub edited: &'a str,
    pub now_ms: i64,
}

/// One writer's claim on a file it changed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Claim<'a> {
    pub tree: &'a str,
    pub session: &'a str,
    pub agent: &'a str,
    pub label: &'a str,
    pub rel: &'a str,
    pub head: &'a str,
    pub now_ms: i64,
}

#[derive(Clone, Debug)]
pub struct AgentEntry {
    pub agent: String,
    pub beat_at: i64,
    /// "hold" or "claim".
    pub kind: &'static str,
}

#[derive(Clone, Debug)]
pub struct Holders {
    pub dir: String,
}

impl Holders {
    fn tree_dir(&self, tree: &str) -> String {
        join(&[&self.dir, &tree_hash(tree)])
    }

    fn entry_file(&self, tree: &str, session: &str) -> String {
        join(&[&self.tree_dir(tree), &file_name(session)])
    }

    /// The folder of the registry for its own files, which no reader lists. Beside the registry they would lie in the
    /// Claude home itself, where a new file takes about 16 ms and here one (KIT-T2599).
    fn own_file(&self, name: &str) -> std::io::Result<String> {
        let dir = join(&[&self.dir, WRITES_DIR]);
        fs::create_dir_all(&dir)?;
        Ok(join(&[&dir, name]))
    }

    /// Written whole in a file of its own and moved over the old one: two writers of one entry never mix their bytes,
    /// and no reader meets half of one.
    fn write_entry(&self, file: &str, entry: Entry) -> std::io::Result<()> {
        static WRITES: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(jspath::dirname(Style::native(), file))?;
        let text = jstext::to_json(&Value::Object(entry));
        let temp = self.own_file(&format!("{}-{}.tmp", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)))?;
        fs::write(&temp, &text)?;
        fs::rename(&temp, file).or_else(|_| {
            // A file another program holds open cannot be replaced; it is still written.
            let _ = remove(&temp);
            fs::write(file, &text)
        })
    }

    /// The turn to read a claim record and write it back: a writer may give one file back while it claims another. Letting
    /// go of the file gives the turn back, as the end of its program does. `None` when it could not be had in time; the
    /// record is then rewritten without it.
    fn claim_turn(&self) -> Option<File> {
        let turn = File::create(self.own_file("claims.turn").ok()?).ok()?;
        let end = Instant::now() + TURN_WAIT;
        while let Err(TryLockError::WouldBlock) = turn.try_lock() {
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(TURN_RETRY);
        }
        Some(turn)
    }

    fn claims_root(&self) -> String {
        join(&[&self.dir, CLAIMS_DIR])
    }

    fn claim_tree_dir(&self, tree: &str) -> String {
        join(&[&self.claims_root(), &tree_hash(tree)])
    }

    /// True before anything was recorded, when there is no claim to read. A registry that cannot be looked at is not
    /// absent. The claim checks ask this first; a strict read by itself refuses a missing registry.
    pub fn never_written(&self) -> bool {
        matches!(Path::new(&self.dir).try_exists(), Ok(false))
    }

    /// The entry files of one checkout's folder. With `strict`, only a folder absent from an existing registry is empty.
    fn entry_paths(&self, dir: &str, strict: bool) -> std::io::Result<Vec<String>> {
        match list(dir) {
            Ok(names) => Ok(names.iter().map(|name| join(&[dir, name])).collect()),
            Err(e) if strict && !(e.kind() == ErrorKind::NotFound && Path::new(&self.dir).exists()) => Err(e),
            Err(_) => Ok(Vec::new()),
        }
    }

    /// Records or refreshes a session's hold on the checkout.
    pub fn beat(&self, beat: &Beat) {
        if beat.tree.is_empty() || beat.session.is_empty() {
            return;
        }
        let file = self.entry_file(beat.tree, beat.session);
        let prev = previous_entry(&file);
        let prev = prev.as_ref();
        let refused: Vec<Value> =
            prev.map(|p| strings(p, "refused")).unwrap_or_default().into_iter().filter(|f| f.as_str() != Some(beat.edited)).collect();
        let since = prev.and_then(|p| p.get("since")).filter(|v| v.as_f64() != Some(0.0) && !v.is_null()).cloned();
        let mut entry = Map::new();
        entry.insert("tree".into(), beat.tree.into());
        entry.insert("session".into(), beat.session.into());
        entry.insert("label".into(), or_text(beat.label, prev, "label"));
        entry.insert("agent".into(), or_text(beat.agent, prev, "agent"));
        entry.insert("origin".into(), or_text(beat.origin, prev, "origin"));
        entry.insert("since".into(), since.unwrap_or_else(|| beat.now_ms.into()));
        entry.insert("beatAt".into(), beat.now_ms.into());
        entry.insert("refused".into(), Value::Array(refused));
        entry.insert("legacySeen".into(), Value::Object(prev.map(|p| object(p, "legacySeen")).unwrap_or_default()));
        // A heartbeat never breaks the tool call that carried it.
        let _ = self.write_entry(&file, entry);
    }

    /// Notes an edit refused to the session: its write ledger still lists the path, but it never changed it.
    pub fn refuse_edit(&self, tree: &str, session: &str, path: &str, now_ms: i64) {
        if tree.is_empty() || session.is_empty() {
            return;
        }
        let file = self.entry_file(tree, session);
        let mut entry = previous_entry(&file).unwrap_or_else(|| {
            let mut fresh = Map::new();
            fresh.insert("tree".into(), tree.into());
            fresh.insert("session".into(), session.into());
            fresh.insert("since".into(), now_ms.into());
            fresh.insert("beatAt".into(), now_ms.into());
            fresh
        });
        let mut refused: Vec<Value> = Vec::new();
        for item in strings(&entry, "refused").into_iter().chain([path.into()]) {
            if !refused.contains(&item) {
                refused.push(item);
            }
        }
        refused.drain(..refused.len().saturating_sub(MAX_REFUSED));
        entry.insert("refused".into(), Value::Array(refused));
        let _ = self.write_entry(&file, entry);
    }

    /// `(file, first_seen_ms)` for claims with no recorded write HEAD; "just now" when the entry cannot be kept.
    pub fn note_legacy_claims(&self, tree: &str, session: &str, files: &[String], now_ms: i64) -> Vec<(String, i64)> {
        let just_now = || files.iter().map(|f| (f.clone(), now_ms)).collect();
        let path = self.entry_file(tree, session);
        let Some(mut entry) = read_entry(&path) else {
            return just_now();
        };
        let mut seen = object(&entry, "legacySeen");
        let mut fresh = false;
        for file in files {
            if !seen.contains_key(file) {
                seen.insert(file.clone(), now_ms.into());
                fresh = true;
            }
        }
        let out = files.iter().map(|f| (f.clone(), seen.get(f).and_then(Value::as_f64).map_or(now_ms, |v| v as i64))).collect();
        if fresh {
            entry.insert("legacySeen".into(), Value::Object(seen));
            if self.write_entry(&path, entry).is_err() {
                return just_now();
            }
        }
        out
    }

    /// Holds inside the window, each with `file` added. With `strict`, an unreadable registry is an error; an entry a
    /// day old is removed.
    pub fn live_holders(&self, tree: &str, now_ms: i64, strict: bool) -> std::io::Result<Vec<Entry>> {
        let read = || -> std::io::Result<Vec<Entry>> {
            let mut live = Vec::new();
            for file in self.entry_paths(&self.tree_dir(tree), strict)? {
                let Some(mut entry) = entry_of(&file, strict, now_ms)? else {
                    continue;
                };
                let age = age(now_ms, &entry);
                if age >= PRUNE_AFTER_MS as f64 {
                    remove(&file)?;
                } else if age < HOLDER_WINDOW_MS as f64 {
                    entry.insert("file".into(), file.into());
                    live.push(entry);
                }
            }
            Ok(live)
        };
        match read() {
            Err(e) if strict => Err(e),
            other => Ok(other.unwrap_or_default()),
        }
    }

    pub fn release_tree(&self, tree: &str, session: &str) {
        // Nothing held is no fault.
        let _ = remove(&self.entry_file(tree, session));
    }

    /// Drops every hold and file claim whose last writer was the agent. A claim's file is named after its writer and a hold
    /// silent for a day binds nobody, so neither another writer's claims nor such holds are opened: the registry keeps
    /// hundreds of both.
    pub fn release_agent(&self, agent: &str) {
        if agent.is_empty() {
            return;
        }
        let drop_own = |file: &str| match read_entry(file) {
            Some(e) if text(&e, "agent") == agent => remove(file),
            _ => Ok(()),
        };
        let long_silent = |file: &str| {
            let written = fs::metadata(file).and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
            written.is_some_and(|age| age.as_millis() >= PRUNE_AFTER_MS as u128)
        };
        let own_claim = format!(".{}", file_name(agent));
        for dir in names_in(&self.dir).folders.iter().filter(|d| !OTHER_DIRS.contains(&d.as_str())) {
            let dir = join(&[&self.dir, dir]);
            for file in names_in(&dir).others.iter().map(|name| join(&[&dir, name])).filter(|file| !long_silent(file)) {
                // One that cannot be removed lapses on its own.
                let _ = drop_own(&file);
            }
        }
        for dir in &names_in(&self.claims_root()).folders {
            let dir = join(&[&self.claims_root(), dir]);
            for name in names_in(&dir).others.iter().filter(|name| name.ends_with(&own_claim)) {
                let _ = self.end_claims(&join(&[&dir, name]), agent);
            }
        }
    }

    /// `release_agent` confined to the named checkouts.
    pub fn release_agent_in(&self, agent: &str, trees: &[String]) {
        if agent.is_empty() {
            return;
        }
        for tree in trees {
            // A folder that is not there holds nothing.
            let _ = each_file(&self.tree_dir(tree), |file| match read_entry(file) {
                Some(e) if text(&e, "agent") == agent => remove(file),
                _ => Ok(()),
            });
            let _ = each_file(&self.claim_tree_dir(tree), |file| self.end_claims(file, agent));
        }
    }

    /// Removes a claim record of an agent that ended; the agent may be resumed, so what it held is kept for it.
    fn end_claims(&self, file: &str, agent: &str) -> std::io::Result<()> {
        let Some(entry) = read_entry(file).filter(|entry| text(entry, "agent") == agent) else { return Ok(()) };
        self.keep_given_back(&entry);
        remove(file)
    }

    /// Every hold and claim of the agent named by `id`: the full id, or a prefix of at least eight characters.
    pub fn agent_entries(&self, id: &str) -> Vec<AgentEntry> {
        let mut found = Vec::new();
        if id.encode_utf16().count() < MIN_AGENT_PREFIX {
            return found;
        }
        let mut scan = |dir: String, kind: &'static str| {
            let _ = each_file(&dir, |file| {
                if let Some(e) = read_entry(file) {
                    let agent = text(&e, "agent");
                    if !agent.is_empty() && agent.starts_with(id) {
                        let beat_at = e.get("beatAt").and_then(Value::as_f64).unwrap_or(0.0) as i64;
                        found.push(AgentEntry { agent: agent.to_string(), beat_at, kind });
                    }
                }
                Ok(())
            });
        };
        let mut walk = || -> std::io::Result<()> {
            for dir in list(&self.dir)?.into_iter().filter(|d| !OTHER_DIRS.contains(&d.as_str())) {
                scan(join(&[&self.dir, &dir]), "hold");
            }
            for dir in list(&self.claims_root())? {
                scan(join(&[&self.claims_root(), &dir]), "claim");
            }
            Ok(())
        };
        // An empty registry holds nothing.
        let _ = walk();
        found
    }

    /// Records that the writer changed `rel` at `head`; the newest claim moves last and the oldest fall off.
    pub fn claim_file(&self, claim: &Claim) {
        if claim.tree.is_empty() || claim.session.is_empty() || claim.rel.is_empty() {
            return;
        }
        let name = file_name(&format!("{}.{}", claim.session, claim.agent));
        let file = join(&[&self.claim_tree_dir(claim.tree), &name]);
        let _turn = self.claim_turn();
        let prev = previous_entry(&file).unwrap_or_default();
        let mut claims = object(&prev, "claims");
        claims.shift_remove(claim.rel);
        claims.insert(claim.rel.into(), claim.head.into());
        let excess = claims.len().saturating_sub(MAX_CLAIMS);
        let kept: Map<String, Value> = claims.into_iter().skip(excess).collect();
        let mut entry = Map::new();
        entry.insert("tree".into(), claim.tree.into());
        entry.insert("session".into(), claim.session.into());
        entry.insert("agent".into(), claim.agent.into());
        entry.insert("label".into(), or_text(claim.label, Some(&prev), "label"));
        entry.insert("beatAt".into(), claim.now_ms.into());
        entry.insert("claims".into(), Value::Object(kept));
        // A claim record never breaks the tool call that carried it.
        let _ = self.write_entry(&file, entry);
        self.forget_given_back(claim.tree, claim.rel, |agent| agent != claim.agent);
    }

    /// Drops one writer's claim on `rel`; its other claims stand. A writer is its agent id, or its session when it is a main
    /// thread. Tells whether it held one.
    pub fn release_claim(&self, tree: &str, session: &str, agent: &str, rel: &str) -> bool {
        let is_own = |entry: &Entry| text(entry, "agent") == agent && (!agent.is_empty() || text(entry, "session") == session);
        let own_records = self.entry_paths(&self.claim_tree_dir(tree), false).unwrap_or_default().into_iter().filter(|file| read_entry(file).is_some_and(|entry| is_own(&entry)));
        let own_records: Vec<String> = own_records.collect();
        let mut dropped = false;
        self.forget_given_back(tree, rel, |who| who == agent);
        let _turn = self.claim_turn();
        for file in own_records {
            // Read again: the writer may have claimed a file since.
            let Some(mut entry) = read_entry(&file).filter(is_own) else { continue };
            let mut claims = object(&entry, "claims");
            if claims.shift_remove(rel).is_none() {
                continue;
            }
            let left = if claims.is_empty() {
                remove(&file)
            } else {
                entry.insert("claims".into(), Value::Object(claims));
                self.write_entry(&file, entry)
            };
            dropped |= left.is_ok();
        }
        dropped
    }

    /// Writers of every session in `tree` with a claim still standing: a subagent for two hours after its last write,
    /// a main thread for the holder window.
    pub fn live_claimants(&self, tree: &str, now_ms: i64, strict: bool) -> std::io::Result<Vec<Entry>> {
        let read = || -> std::io::Result<Vec<Entry>> {
            let mut live = Vec::new();
            for file in self.entry_paths(&self.claim_tree_dir(tree), strict)? {
                let Some(entry) = entry_of(&file, strict, now_ms)? else {
                    continue;
                };
                let window = if text(&entry, "agent").is_empty() { HOLDER_WINDOW_MS } else { AGENT_CLAIM_WINDOW_MS };
                if age(now_ms, &entry) < window as f64 {
                    live.push(entry);
                }
            }
            Ok(live)
        };
        match read() {
            Err(e) if strict => Err(e),
            other => Ok(other.unwrap_or_default()),
        }
    }
}
