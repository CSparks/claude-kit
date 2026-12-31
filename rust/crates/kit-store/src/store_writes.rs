//! What the work store's verbs wrote (hooks/lib/store-record.mjs), so the check of shell calls knows a verb's write from
//! the file itself, whatever the command looked like. A record holds the file's size and time as the verb found it and
//! left it, and the hash of what it left; records chain from the file as it stood before a call to the file as it is.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use kit_base::{whole_write, Env};
use serde_json::{json, Value};

use crate::tool_writes::hash_of;
use crate::turn_state::TurnStore;

const FILE: &str = "store-writes.jsonl";
/// A longer file keeps the records of this last while only.
const MAX_BYTES: u64 = 1 << 20;
const KEPT_MS: i64 = 60 * 60 * 1000;

/// Size and time of last change, in nanoseconds; `None` for no file.
pub type Stamp = Option<(u64, u128)>;

thread_local! {
    static CHANGED: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Captures synchronous store writes on this request thread, including both ends of moves.
/// Restores the previous collection even on an early return or panic.
#[must_use]
pub struct Changes(Option<Vec<String>>, std::marker::PhantomData<std::rc::Rc<()>>);

impl Changes {
    pub fn begin() -> Self {
        Self(CHANGED.replace(Some(Vec::new())), std::marker::PhantomData)
    }

    pub fn finish(self) -> Vec<String> {
        CHANGED.take().unwrap_or_default()
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        CHANGED.set(self.0.take());
    }
}

pub fn stamp_of(path: &str) -> Stamp {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    Some((meta.len(), meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos()))
}

/// The name a file is recorded under: its real folder and its name, without regard to case on Windows.
fn key(path: &str) -> String {
    let path = Path::new(path);
    let folder = path.parent().and_then(|folder| std::fs::canonicalize(folder).ok());
    let real = folder.zip(path.file_name()).map_or_else(|| path.to_path_buf(), |(folder, name)| folder.join(name));
    let text = real.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
}

fn hash_at(path: &str) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| hash_of(&bytes))
}

fn packed(stamp: Stamp) -> Value {
    stamp.map_or(Value::Null, |(size, time)| json!([size, time.to_string()]))
}

fn unpacked(value: &Value) -> Stamp {
    Some((value.get(0)?.as_u64()?, value.get(1)?.as_str()?.parse().ok()?))
}

/// Leaves the records of the last hour in a file that has grown long.
fn shorten(file: &Path, now_ms: i64) {
    if !std::fs::metadata(file).is_ok_and(|meta| meta.len() > MAX_BYTES) {
        return;
    }
    let Ok(records) = std::fs::read_to_string(file) else { return };
    let time = |line: &str| serde_json::from_str::<Value>(line).ok().and_then(|record| record["t"].as_i64());
    let kept: String = records.lines().filter(|line| time(line).is_some_and(|t| t >= now_ms - KEPT_MS)).map(|line| format!("{line}\n")).collect();
    let _ = whole_write::write(file, kept);
}

/// Records that a verb took `path` from `before` to what it is now.
pub fn record_store_write(turns: &TurnStore, path: &str, before: Stamp, now_ms: i64) {
    CHANGED.with_borrow_mut(|paths| {
        if let Some(paths) = paths {
            paths.push(path.to_string());
        }
    });
    static TURN: Mutex<()> = Mutex::new(());
    if turns.dry_run || std::fs::create_dir_all(&turns.dir).is_err() {
        return;
    }
    let line = json!({ "p": key(path), "b": packed(before), "a": packed(stamp_of(path)), "h": hash_at(path), "t": now_ms });
    let file = Path::new(&turns.dir).join(FILE);
    let _held = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    shorten(&file, now_ms);
    // A lost record only means the change is named.
    if let Ok(mut held) = std::fs::File::options().append(true).create(true).open(file) {
        let _ = held.write_all(format!("{line}\n").as_bytes());
    }
}

/// Writes a file of the store as one of its verbs: whole, and recorded.
pub fn write_as_verb(env: &Env, path: &str, text: &str, now_ms: i64) -> io::Result<()> {
    // A regenerated view with identical bytes may already contain unrelated edits.
    if CHANGED.with_borrow(Option::is_some) && std::fs::read(path).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    let before = stamp_of(path);
    whole_write::write(path, text)?;
    record_store_write(&TurnStore::of(env), path, before, now_ms);
    Ok(())
}

/// Adds to the end of a file of the store as one of its verbs.
pub fn append_as_verb(env: &Env, path: &str, text: &str, now_ms: i64) -> io::Result<()> {
    let before = stamp_of(path);
    std::fs::File::options().append(true).create(true).open(path)?.write_all(text.as_bytes())?;
    record_store_write(&TurnStore::of(env), path, before, now_ms);
    Ok(())
}

/// Removes a file of the store as one of its verbs.
pub fn remove_as_verb(env: &Env, path: &str, now_ms: i64) -> io::Result<()> {
    let before = stamp_of(path);
    std::fs::remove_file(path)?;
    record_store_write(&TurnStore::of(env), path, before, now_ms);
    Ok(())
}

/// Moves a file and records both ends; `held` is what stood at `to` before the verb.
fn move_over(env: &Env, from: &str, to: &str, held: Stamp, now_ms: i64) -> io::Result<()> {
    let before = stamp_of(from);
    std::fs::rename(from, to)?;
    let turns = TurnStore::of(env);
    record_store_write(&turns, from, before, now_ms);
    record_store_write(&turns, to, held, now_ms);
    Ok(())
}

/// Moves a file of the store as one of its verbs. One that stands at `to` is replaced.
pub fn move_as_verb(env: &Env, from: &str, to: &str, now_ms: i64) -> io::Result<()> {
    move_over(env, from, to, stamp_of(to), now_ms)
}

/// Makes an empty file in `folder` that no other writer can make too, by `name` or that name with a number: `a.md`,
/// `a-2.md`. Returns the name.
fn claimed(folder: &str, name: &str) -> io::Result<String> {
    let (stem, ending) = name.rfind('.').map_or((name, ""), |at| name.split_at(at));
    for number in 1.. {
        let free = if number == 1 { name.to_string() } else { format!("{stem}-{number}{ending}") };
        match std::fs::File::options().write(true).create_new(true).open(Path::new(folder).join(&free)) {
            Ok(_) => return Ok(free),
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {}
            Err(why) => return Err(why),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Fills a claimed file, which goes again when that fails. Returns its name.
fn filled(folder: &str, name: &str, fill: impl FnOnce(&str) -> io::Result<()>) -> io::Result<String> {
    let free = claimed(folder, name)?;
    let path = Path::new(folder).join(&free).to_string_lossy().into_owned();
    fill(&path).inspect_err(|_| drop(std::fs::remove_file(&path)))?;
    Ok(free)
}

/// [`write_as_verb`] for a new file of `folder`, by `name` or, when another file has it, the next free one. Returns the name.
pub fn write_new_as_verb(env: &Env, folder: &str, name: &str, text: &str, now_ms: i64) -> io::Result<String> {
    filled(folder, name, |path| {
        whole_write::write(path, text)?;
        record_store_write(&TurnStore::of(env), path, None, now_ms);
        Ok(())
    })
}

/// [`move_as_verb`] into `folder`, by `name` or, when another file has it, the next free one. Returns the name.
pub fn move_new_as_verb(env: &Env, from: &str, folder: &str, name: &str, now_ms: i64) -> io::Result<String> {
    filled(folder, name, |to| move_over(env, from, to, None, now_ms))
}

/// True when the verbs' records since `since_ms` lead from `before` through `listed`, and the file still holds what the
/// last of them left. A write by anyone else breaks the chain or leaves another text.
pub fn verbs_left(turns: &TurnStore, path: &str, before: Stamp, listed: Stamp, since_ms: i64) -> bool {
    let Ok(records) = std::fs::read_to_string(Path::new(&turns.dir).join(FILE)) else { return false };
    let wanted = key(path);
    let (mut at, mut last, mut passed) = (before, None, false);
    for record in records.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let ours = record["p"].as_str() == Some(wanted.as_str()) && record["t"].as_i64().is_some_and(|t| t >= since_ms);
        if ours && unpacked(&record["b"]) == at {
            at = unpacked(&record["a"]);
            last = Some(record["h"].as_str().map(str::to_string));
            passed |= at == listed;
        }
    }
    passed && last.is_some_and(|hash| hash == hash_at(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * KEPT_MS;

    struct Place {
        env: Env,
        dir: String,
    }

    impl Place {
        fn new(name: &str) -> Place {
            let dir = std::env::temp_dir().join(format!("kit-store-writes-{name}-{}", std::process::id())).to_string_lossy().replace('\\', "/");
            std::fs::create_dir_all(format!("{dir}/turns")).unwrap();
            Place { env: Env::from_pairs([("CLAUDE_KIT_TURN_STATE", format!("{dir}/turns").as_str())]), dir }
        }

        fn at(&self, name: &str) -> String {
            format!("{}/{name}", self.dir)
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.at(name)).unwrap()
        }

        fn is_known(&self, name: &str, before: Stamp) -> bool {
            verbs_left(&TurnStore::of(&self.env), &self.at(name), before, stamp_of(&self.at(name)), NOW)
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn a_new_file_takes_a_free_name_and_replaces_none() {
        let place = Place::new("free");
        let names: Vec<String> = ["one", "two", "three"].iter().map(|text| write_new_as_verb(&place.env, &place.dir, "a.b.md", text, NOW).unwrap()).collect();
        assert_eq!(names, ["a.b.md", "a.b-2.md", "a.b-3.md"]);
        assert_eq!(names.iter().map(|name| place.read(name)).collect::<Vec<_>>(), ["one", "two", "three"]);
        assert!(names.iter().all(|name| place.is_known(name, None)));

        let from = stamp_of(&place.at("a.b.md"));
        std::fs::create_dir(place.at("to")).unwrap();
        std::fs::write(place.at("to/a.b.md"), "held").unwrap();
        assert_eq!(move_new_as_verb(&place.env, &place.at("a.b.md"), &place.at("to"), "a.b.md", NOW).unwrap(), "a.b-2.md");
        assert_eq!((place.read("to/a.b.md").as_str(), place.read("to/a.b-2.md").as_str()), ("held", "one"));
        assert!(place.is_known("a.b.md", from) && place.is_known("to/a.b-2.md", None));
        // A move that fails leaves no empty file under the name it took.
        assert!(move_new_as_verb(&place.env, &place.at("none.md"), &place.at("to"), "none.md", NOW).is_err());
        assert!(!Path::new(&place.at("to/none.md")).exists());
    }

    #[test]
    fn an_addition_and_a_move_are_on_record() {
        let place = Place::new("append");
        std::fs::write(place.at("log"), "a").unwrap();
        let before = stamp_of(&place.at("log"));
        append_as_verb(&place.env, &place.at("log"), "b", NOW).unwrap();
        assert!(place.read("log") == "ab" && place.is_known("log", before));
        move_as_verb(&place.env, &place.at("log"), &place.at("moved"), NOW).unwrap();
        assert!(place.is_known("log", before) && place.is_known("moved", None));
        std::fs::write(place.at("moved"), "by hand").unwrap();
        assert!(!place.is_known("moved", None));
    }

    #[test]
    fn a_long_record_keeps_its_last_hour() {
        let place = Place::new("long");
        let old = format!("{}\n", json!({ "p": "x", "t": NOW - 2 * KEPT_MS }));
        std::fs::write(place.at(&format!("turns/{FILE}")), old.repeat(MAX_BYTES as usize / old.len() + 1)).unwrap();
        for name in ["one", "two"] {
            write_as_verb(&place.env, &place.at(name), name, NOW).unwrap();
        }
        assert_eq!(place.read(&format!("turns/{FILE}")).lines().count(), 2);
        assert!(place.is_known("one", None) && place.is_known("two", None));
    }
}
