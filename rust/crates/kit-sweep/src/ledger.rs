//! What the machine's build folders held when last measured, so no build has to walk them. The JavaScript reads and writes the
//! same files (scripts/build-sweep/ledger.mjs).
//!
//! One file per folder, profile and drive, each replaced whole: builds at once never lose each other's entry, and a file that
//! cannot be read counts as absent.

use std::collections::HashMap;
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::{jsjson, jstext, whole_write, Env};
use kit_broker::builds::ledger::{file_of, ledger_dir, ITEMS, MEASURE, SIZES};
use kit_broker::lock::{hostname, pid_alive};
use serde_json::{json, Map, Value};

use crate::inventory::{Item, Kind, Size};
use crate::stat::{exists, join, listed};

const FOLDER: &str = "folder";
const DRIVE: &str = "drive";
const NOTE: &str = "note";
const CLAIM: &str = "sweep.lock";

pub struct Ledger {
    dir: String,
}

fn read_json(file: &str) -> Option<Value> {
    jsjson::parse(&String::from_utf8_lossy(&std::fs::read(file).ok()?)).ok().filter(|value| !value.is_null())
}

fn size_of(value: &Value) -> Option<Size> {
    let links = value["links"].as_array()?.iter().filter_map(|link| Some((link[0].as_str()?.to_string(), link[1].as_u64()?))).collect();
    Some(Size { at: value["at"].as_f64()?, own: value["own"].as_u64()?, freed: value["freed"].as_u64()?, links })
}

fn item_of(profile: &str, value: &Value) -> Option<Item> {
    let paths = value["paths"].as_array()?.iter().map(|path| Some(join(profile, path.as_str()?))).collect::<Option<Vec<_>>>()?;
    Some(Item::new(Kind::named(value["kind"].as_str()?)?, value["name"].as_str()?, paths, value["bytes"].as_u64()?, value["lastUse"].as_f64()?))
}

impl Ledger {
    pub fn of(env: &Env) -> Ledger {
        Ledger { dir: ledger_dir(env) }
    }

    fn file(&self, kind: &str, key: &str) -> String {
        file_of(&self.dir, kind, key)
    }

    /// A record that cannot be written is measured again next time.
    fn write(&self, kind: &str, key: &str, value: &Value) {
        let _ = std::fs::create_dir_all(&self.dir).and_then(|()| whole_write::write(self.file(kind, key), jstext::to_json(value)));
    }

    /// Keeps that `dir`, a full path, is a build folder.
    pub fn remember_folder(&self, dir: &str) {
        if !exists(&self.file(FOLDER, dir)) {
            self.write(FOLDER, dir, &json!({ "dir": dir }));
        }
    }

    pub fn forget_folder(&self, dir: &str) {
        let _ = std::fs::remove_file(self.file(FOLDER, dir));
    }

    /// The build folders seen so far, by a walk or by a build.
    pub fn known_folders(&self) -> Vec<String> {
        let is_one = |name: &str| name.starts_with("folder-") && name.ends_with(".json");
        let files = listed(&self.dir).unwrap_or_default();
        let dirs = files.iter().filter(|entry| is_one(&entry.name)).filter_map(|entry| read_json(&join(&self.dir, &entry.name))?["dir"].as_str().map(str::to_string));
        dirs.filter(|dir| !dir.is_empty()).collect()
    }

    pub fn measure(&self, profile: &str) -> Option<Value> {
        read_json(&self.file(MEASURE, profile))
    }

    pub fn sizes(&self, profile: &str) -> HashMap<String, Size> {
        let read = read_json(&self.file(SIZES, profile)).unwrap_or(Value::Null);
        read.as_object().into_iter().flatten().filter_map(|(dir, size)| Some((dir.clone(), size_of(size)?))).collect()
    }

    /// `None` with no list on record.
    pub fn items(&self, profile: &str) -> Option<Vec<Item>> {
        let read = read_json(&self.file(ITEMS, profile))?;
        Some(read.as_array()?.iter().filter_map(|item| item_of(profile, item)).collect())
    }

    pub fn write_measure(&self, profile: &str, mut record: Value, sizes: &[(String, Size)], items: Option<&[Item]>) {
        record["profile"] = profile.into();
        self.write(MEASURE, profile, &record);
        let of_size = |size: &Size| json!({ "at": size.at, "own": size.own, "freed": size.freed, "links": size.links });
        self.write(SIZES, profile, &Value::Object(sizes.iter().map(|(dir, size)| (dir.clone(), of_size(size))).collect::<Map<_, _>>()));
        let Some(items) = items else { return };
        let of_item = |item: &Item| {
            let paths: Vec<String> = item.paths.iter().map(|path| jspath::relative(Style::native(), profile, path)).collect();
            json!({ "kind": item.kind.text(), "name": item.name, "paths": paths, "bytes": item.bytes, "lastUse": item.last_use })
        };
        self.write(ITEMS, profile, &Value::Array(items.iter().map(of_item).collect()));
    }

    /// `{ lastClearing, exhaustedAt, accessTimes, probedAt }` of one drive.
    pub fn drive(&self, id: &str) -> Value {
        read_json(&self.file(DRIVE, id)).filter(Value::is_object).unwrap_or_else(|| json!({}))
    }

    pub fn patch_drive(&self, id: &str, patch: Value) {
        let mut record = self.drive(id);
        record["id"] = id.into();
        for (key, value) in patch.as_object().into_iter().flatten() {
            record[key] = value.clone();
        }
        self.write(DRIVE, id, &record);
    }

    /// One small value of the sweep itself.
    pub fn note(&self, name: &str) -> Option<Value> {
        read_json(&self.file(NOTE, name))
    }

    pub fn write_note(&self, name: &str, value: &Value) {
        self.write(NOTE, name, value);
    }

    /// The right to sweep, which one sweep of this machine has at a time; `None` while a live one has it. A dead holder's is
    /// taken over.
    pub fn claim(&self) -> Option<Claim> {
        let file = join(&self.dir, CLAIM);
        std::fs::create_dir_all(&self.dir).ok()?;
        let take = || {
            let mut made = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).ok()?;
            let held = Claim(file.clone());
            made.write_all(json!({ "pid": std::process::id(), "host": hostname() }).to_string().as_bytes()).ok()?;
            Some(held)
        };
        take().or_else(|| {
            let holder = read_json(&file);
            if holder.is_some_and(|holder| holder["host"].as_str() == Some(&hostname()) && holder["pid"].as_i64().is_some_and(pid_alive)) {
                return None;
            }
            let _ = std::fs::remove_file(&file);
            take()
        })
    }
}

/// Dropping it, by a panic too, lets the next sweep in.
pub struct Claim(String);

impl Drop for Claim {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
