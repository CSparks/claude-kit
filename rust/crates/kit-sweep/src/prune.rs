//! Which items of a drive go, in what order, and their removal.
//!
//! Compile cache goes before anything a build or a run links: first the sessions of a crate that a newer session of it has
//! superseded, then the other sessions, then the rest. Within each the least recently used goes first, and within one day of use
//! test programs before other units. Nothing used in the last two hours goes.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_store::tickets::js_text::locale_compare;

use crate::discover::linked_profile;
use crate::generations::{parse_name, Hash};
use crate::inventory::{Item, Kind, Reason};
use crate::stat::{entries, join, stat};

const RETRIES: u32 = 2;
const RETRY_WAIT: Duration = Duration::from_millis(100);
const MS_PER_HOUR: f64 = 3_600_000.0;
const MS_PER_DAY: f64 = 24.0 * MS_PER_HOUR;
const RECENT_MS: f64 = 2.0 * MS_PER_HOUR;
/// The library, test and check builds of a crate keep sessions under one name, so recent use is what tells a live one apart.
const IN_USE_KEEP_MS: f64 = 12.0 * MS_PER_HOUR;
const STALE_MS: f64 = MS_PER_DAY;
const CLEARABLE: [(&str, Hash); 5] = [
    ("deps", Hash::Artifact),
    ("examples", Hash::Artifact),
    ("build", Hash::Artifact),
    (".fingerprint", Hash::Artifact),
    ("incremental", Hash::Incremental),
];

/// Whether anything at or under `path` was changed at or after `cutoff`.
pub fn touched_since(path: &str, cutoff: f64) -> bool {
    inspected_since(path, cutoff, crate::stat::listed)
}

/// A tree is idle only when every entry could be inspected without following links.
fn inspected_since(path: &str, cutoff: f64, list: fn(&str) -> Option<Vec<crate::stat::Entry>>) -> bool {
    let Some(found) = stat(path) else { return true };
    found.is_link || found.modified_ms >= cutoff || (found.is_dir && list(path).is_none_or(|entries| {
        entries.iter().any(|entry| inspected_since(&join(path, &entry.name), cutoff, list))
    }))
}

fn walk_size(path: &str) -> u64 {
    match stat(path) {
        Some(found) if found.is_dir => entries(path).iter().map(|entry| walk_size(&join(path, &entry.name))).sum(),
        Some(found) if !found.is_link => found.size,
        _ => 0,
    }
}

/// The bytes under `path`. No link is followed but that of a moved profile folder directly in it.
pub fn tree_size(path: &str) -> u64 {
    let linked = entries(path).iter().filter_map(|entry| linked_profile(&join(path, &entry.name))).map(|real| walk_size(&real)).sum::<u64>();
    walk_size(path) + linked
}

/// The places of the newest session of each crate of each profile; every other session of that crate is superseded.
fn newest_sessions(items: &[Item]) -> HashSet<usize> {
    let mut newest: HashMap<(Option<usize>, Option<String>), usize> = HashMap::new();
    for (at, item) in items.iter().enumerate().filter(|(_, item)| item.kind == Kind::Incremental) {
        let of_crate = (item.profile, parse_name(&item.name, Hash::Incremental).map(|named| named.of_crate));
        let known = newest.entry(of_crate).or_insert(at);
        if items[*known].last_use < item.last_use {
            *known = at;
        }
    }
    newest.into_values().collect()
}

/// What a folder in use can give up: the sessions a newer one of their crate superseded and no build used lately.
pub fn superseded_sessions(items: Vec<Item>, now: f64) -> Vec<Item> {
    let current = newest_sessions(&items);
    let is_old = |(at, item): &(usize, Item)| item.kind == Kind::Incremental && !current.contains(at) && now - item.last_use >= IN_USE_KEEP_MS;
    items.into_iter().enumerate().filter(is_old).map(|(_, item)| item).collect()
}

/// The compile caches no build used for over a day: what a filling drive gives up before it is past a limit.
pub fn stale_caches(items: Vec<Item>, now: f64) -> Vec<Item> {
    items.into_iter().filter(|item| item.kind == Kind::Incremental && now - item.last_use >= STALE_MS).collect()
}

/// The items to clear for `need` bytes, in the order they go; none when nothing is needed.
pub fn choose_items(items: Vec<Item>, need: f64, now: f64) -> Vec<Item> {
    let current = newest_sessions(&items);
    let tier = |at: usize, item: &Item| match item.kind {
        Kind::Incremental => usize::from(current.contains(&at)),
        _ => 2,
    };
    let kind_order = |kind: Kind| match kind {
        Kind::Incremental | Kind::Folder => 0,
        Kind::Test => 1,
        Kind::Unit => 2,
    };
    let days = |item: &Item| ((now - item.last_use) / MS_PER_DAY).floor();
    let mut order: Vec<(usize, Item)> = items.into_iter().enumerate().filter(|(_, item)| now - item.last_use >= RECENT_MS && item.bytes > 0).collect();
    order.sort_by(|(at_a, a), (at_b, b)| {
        let by_use = tier(*at_a, a).cmp(&tier(*at_b, b)).then_with(|| days(b).total_cmp(&days(a)));
        by_use.then_with(|| kind_order(a.kind).cmp(&kind_order(b.kind))).then_with(|| a.last_use.total_cmp(&b.last_use)).then_with(|| locale_compare(&a.name, &b.name))
    });
    let mut left = need;
    let is_needed = |(_, item): &(usize, Item)| {
        let needed = left > 0.0;
        left -= item.bytes as f64;
        needed
    };
    order.into_iter().take_while(is_needed).map(|(_, item)| Item { reason: Some(Reason::Limit), ..item }).collect()
}

/// An item of a profile may name only hash-named entries of cargo's own folders in it, reached through no link.
fn is_clearable(profile: &str, path: &str) -> bool {
    let below = jspath::relative(Style::native(), profile, path);
    let parts: Vec<&str> = below.split(Style::native().sep()).collect();
    let [folder, name] = parts[..] else { return false };
    let Some((_, hash)) = CLEARABLE.iter().find(|(known, _)| *known == folder) else { return false };
    let is_link = |path: &str| stat(path).is_some_and(|found| found.is_link);
    parse_name(name, *hash).is_some() && !is_link(path) && !is_link(&join(profile, folder))
}

fn remove_once(path: &str) -> std::io::Result<()> {
    match stat(path) {
        Some(found) if found.is_dir => std::fs::remove_dir_all(path),
        // A link to a folder goes as the link it is.
        Some(found) if found.is_link => std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path)),
        _ => std::fs::remove_file(path),
    }
}

fn remove(path: &str) -> bool {
    for tried in 0..=RETRIES {
        match remove_once(path) {
            Err(why) if why.kind() != ErrorKind::NotFound => std::thread::sleep(RETRY_WAIT * tried),
            _ => return true,
        }
    }
    matches!(std::fs::symlink_metadata(path), Err(why) if why.kind() == ErrorKind::NotFound)
}

/// Only used on failure. Subtract a conservative upper bound on remaining bytes. Counting
/// every hard link separately can understate progress but never earns space that is still in use.
pub fn partial_bytes(item: &Item) -> u64 {
    fn left(path: &str) -> Option<u64> {
        if !std::path::Path::new(path).try_exists().ok()? {
            return Some(0);
        }
        let found = stat(path)?;
        if found.is_link {
            return None;
        }
        if !found.is_dir {
            return Some(found.size);
        }
        crate::stat::listed(path)?.iter().map(|entry| left(&join(path, &entry.name))).sum()
    }
    // A unit's final fingerprint directory was excluded when the unit was weighed.
    let count = match item.kind {
        Kind::Unit | Kind::Test => item.paths.len().saturating_sub(1),
        _ => item.paths.len(),
    };
    let remaining: Option<u64> = item.paths.iter().take(count).map(|path| left(path)).sum();
    remaining.map_or(0, |bytes| item.bytes.saturating_sub(bytes))
}

/// Deletes the item, true when all of it is gone. `profile` is the folder it lies in; a whole folder has none, and its caller has
/// asked [`crate::safety`]. A path that is no artifact of cargo's in that profile is an error, before anything is deleted.
pub fn remove_item(item: &Item, profile: Option<&str>) -> Result<bool, String> {
    if item.kind != Kind::Folder {
        let profile = profile.unwrap_or_default();
        if let Some(path) = item.paths.iter().find(|path| !is_clearable(profile, path)) {
            return Err(format!("build-sweep: refused to delete {path}: not a cargo artifact of {profile}"));
        }
    }
    Ok(item.paths.iter().all(|path| remove(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "aaaaaaaaaaaaaaaa";

    fn at(dir: &str, parts: &[&str]) -> String {
        parts.iter().fold(dir.to_string(), |dir, part| join(&dir, part))
    }

    #[test]
    fn only_cargos_hash_named_files_are_deleted() {
        let root = std::env::temp_dir().join(format!("kit-sweep-prune-{}", std::process::id())).to_string_lossy().into_owned();
        let profile = at(&root, &["target", "debug"]);
        let good = at(&profile, &["deps", &format!("libserde-{HASH}.rlib")]);
        let source = at(&root, &["src", "main.rs"]);
        for path in [&good, &source] {
            std::fs::create_dir_all(jspath::dirname(Style::native(), path)).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let item = |path: &str| Item::new(Kind::Unit, "u", vec![good.clone(), path.to_string()], 1, 0.0);
        for bad in [source.clone(), at(&profile, &["game.exe"]), at(&profile, &["deps", "helper.dll"]), at(&profile, &["deps", "deeper", &format!("a-{HASH}")]), profile.clone()] {
            assert!(remove_item(&item(&bad), Some(&profile)).is_err(), "{bad}");
        }
        assert!(crate::stat::exists(&good) && crate::stat::exists(&source), "a refusal deletes nothing");
        let gone = at(&profile, &["deps", &format!("gone-{HASH}.d")]);
        assert_eq!(remove_item(&item(&gone), Some(&profile)), Ok(true), "a file that is gone already is no failure");
        assert!(!crate::stat::exists(&good));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cache_goes_first_and_the_oldest_of_it_before_the_rest() {
        let now = 100.0 * MS_PER_DAY;
        let item = |kind, name: &str, days: f64| Item::new(kind, name, vec![name.to_string()], 10, now - days * MS_PER_DAY);
        let items = vec![
            item(Kind::Unit, "unit-old", 9.0),
            item(Kind::Unit, "unit-day", 3.2),
            item(Kind::Test, "test-day", 3.1),
            item(Kind::Incremental, "game-aaaaaaaaaaaaa", 8.0),
            item(Kind::Incremental, "game-bbbbbbbbbbbbb", 2.0),
            item(Kind::Unit, "unit-now", 0.01),
        ];
        let named = |chosen: Vec<Item>| chosen.into_iter().map(|item| item.name).collect::<Vec<_>>();
        assert_eq!(named(choose_items(items.clone(), 1e9, now)), ["game-aaaaaaaaaaaaa", "game-bbbbbbbbbbbbb", "unit-old", "test-day", "unit-day"]);
        assert_eq!(choose_items(items.clone(), 15.0, now).len(), 2, "enough and no more");
        assert!(choose_items(items.clone(), 0.0, now).is_empty());
        assert_eq!(named(superseded_sessions(items.clone(), now)), ["game-aaaaaaaaaaaaa"]);
        assert_eq!(stale_caches(items, now).len(), 2);
    }

    #[test]
    fn missing_metadata_prevents_whole_removal() {
        let missing = std::env::temp_dir().join(format!("kit-unreadable-{}", std::process::id()));
        assert!(touched_since(missing.to_str().unwrap(), f64::MAX));
        std::fs::create_dir(&missing).unwrap();
        assert!(inspected_since(missing.to_str().unwrap(), f64::MAX, |_| None));
        std::fs::remove_dir(missing).unwrap();
    }
}
