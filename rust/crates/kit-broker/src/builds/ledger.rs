//! What the machine's build folders held when last measured (scripts/build-sweep/ledger.mjs): one file for each folder,
//! profile and drive. The crate `kit-sweep` writes them.

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::path_key;
use kit_base::{jstext, Env};
use serde_json::Value;

use super::receipt::sweep_home;

pub fn ledger_dir(env: &Env) -> String {
    jspath::join(Style::native(), &[&sweep_home(env), "claude-kit-build-storage"])
}

/// The record of a profile folder.
pub const MEASURE: &str = "measure";
/// The sizes of the folders in it.
pub const SIZES: &str = "sizes";
/// What may be cleared of it.
pub const ITEMS: &str = "items";

/// The file of the ledger folder `dir` that holds what is known of `key`, a path or a drive.
pub fn file_of(dir: &str, kind: &str, key: &str) -> String {
    jspath::join(Style::native(), &[dir, &format!("{kind}-{}.json", path_key(key))])
}

/// Every profile folder's record; the record of a profile folder that is gone or empty is removed.
pub fn all_measures(env: &Env) -> Vec<Value> {
    let dir = ledger_dir(env);
    let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("measure-") && n.ends_with(".json"))
        .collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    names
        .iter()
        .filter_map(|name| {
            let bytes = std::fs::read(jspath::join(Style::native(), &[&dir, name])).ok()?;
            serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok()
        })
        .filter(|record| {
            let profile = record.get("profile").and_then(Value::as_str).filter(|p| !p.is_empty());
            let (Some(profile), true) = (profile, record.get("total").is_some_and(Value::is_number)) else { return false };
            if std::fs::read_dir(profile).is_ok_and(|mut held| held.next().is_some()) {
                return true;
            }
            for kind in [MEASURE, SIZES, ITEMS] {
                let _ = std::fs::remove_file(file_of(&dir, kind, profile));
            }
            false
        })
        .collect()
}
