//! Deletes chosen items, one profile folder at a time, with nothing building in it.
//!
//! A folder whose lock cannot be had, or that a build enters meanwhile, is left as it is and named. A build of the same folder that
//! starts while the lock is held waits in cargo; its budget hold ends the clearing after the item in hand.
//!
//! Items marked `between` are compile cache of a folder in use, which only cargo reads, and only under its lock: having the lock is
//! proof that no compile reads them. The lock goes back after a while, so a build that arrives waits no longer.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::jspath;
use regex::Regex;

use crate::guard::{comparable, in_use, programs_in, Look};
use crate::inventory::{newest_of, Item, Kind};
use crate::lock::hold_profile;
use crate::machine::{now_ms, Machine};
use crate::prune::{remove_item, touched_since};
use crate::survey::{Folder, Survey};

const RESCAN_MS: f64 = 30_000.0;
const LOCK_HOLD_MS: f64 = 15_000.0;
const NO_LOCK: &str = "cargo holds its lock, or the lock could not be taken";
static SHARED_LIBRARY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.(dll|so|dylib)$").expect("fixed pattern"));

const ELSEWHERE: &str = "it leads to another folder than the one that was judged";

/// Whether a link on the way to `path` was made or changed since the survey found `real` behind it.
fn leads_elsewhere(path: &str, real: &str) -> bool {
    jspath::realpath(path).is_none_or(|now| now != real)
}

/// The items of a profile folder by their name in it, read now.
pub type Present = HashMap<(Kind, String), Item>;

pub struct Clearing<'a> {
    pub survey: &'a Survey,
    pub machine: &'a Machine<'a>,
    /// No item is started after it.
    pub deadline: f64,
}

#[derive(Debug, Default)]
pub struct Cleared {
    pub bytes: u64,
    pub failed: u64,
    /// The folders left as they are, and why.
    pub blocked: Vec<(usize, String)>,
    pub done: Vec<Item>,
    pub partial: Vec<Item>,
}

/// Which items a program running out of the folder needs: its own file, and every shared library.
fn spared_by_programs<'a>(survey: &'a Survey, folder: &Folder, look: &Look) -> impl Fn(&Item) -> bool + 'a {
    let running: HashSet<String> = programs_in(folder, look).into_iter().map(comparable).collect();
    move |item| {
        let real = |path: &str| item.profile.map_or_else(|| path.to_string(), |at| path.replacen(&survey.profiles[at].path, &survey.profiles[at].real, 1));
        let is_needed = |path: &String| SHARED_LIBRARY.is_match(path) || running.contains(&comparable(path)) || running.contains(&comparable(&real(path)));
        !running.is_empty() && item.paths.iter().any(is_needed)
    }
}

fn whole_folder_busy(folder: &Folder, look: &Look) -> Option<String> {
    in_use(folder, look).or_else(|| (!programs_in(folder, look).is_empty()).then(|| "a program is running out of it".to_string()))
}

fn isolate(folder: &Folder, latest: impl FnOnce() -> Look, rename: impl FnOnce() -> std::io::Result<()>) -> Result<(), String> {
    // A program can start during the recursive idle check. Windows can still rename its folder.
    if let Some(busy) = whole_folder_busy(folder, &latest()) {
        return Err(busy);
    }
    rename().map_err(|why| format!("could not isolate idle folder: {why}"))
}

impl Clearing<'_> {
    fn is_late(&self) -> bool {
        now_ms() > self.deadline
    }

    fn take(&self, item: Item, cleared: &mut Cleared) -> Result<(), String> {
        let profile = item.profile.map(|at| self.survey.profiles[at].path.as_str());
        if remove_item(&item, profile)? {
            cleared.bytes += item.bytes;
            cleared.done.push(item);
        } else {
            cleared.failed += 1;
            let bytes = crate::prune::partial_bytes(&item);
            cleared.bytes += bytes;
            cleared.partial.push(Item { bytes, ..item });
        }
        Ok(())
    }

    /// `present` reads the profile under the lock: an item used or gone since it was chosen stays, and what is deleted is what the
    /// item holds now.
    fn clear_profile(&self, at: usize, items: &[Item], present: &mut dyn FnMut(usize) -> Present, cleared: &mut Cleared) -> Result<Option<String>, String> {
        let profile = &self.survey.profiles[at];
        let folder = &self.survey.folders[profile.folder];
        let mut look = self.machine.look();
        let mut looked_at = now_ms();
        if let Some(busy) = in_use(folder, &look) {
            return Ok(Some(busy));
        }
        let Some(_held) = hold_profile(&profile.path) else { return Ok(Some(NO_LOCK.to_string())) };
        if leads_elsewhere(&profile.path, &profile.real) {
            return Ok(Some(ELSEWHERE.to_string()));
        }
        let mut present = present(at);
        for item in items {
            if self.is_late() {
                return Ok(None);
            }
            if now_ms() - looked_at > RESCAN_MS {
                look = self.machine.look();
                looked_at = now_ms();
            } else {
                look.holds = self.machine.holds();
            }
            if let Some(entered) = in_use(folder, &look) {
                return Ok(Some(entered));
            }
            let is_unused = |now: &Item| now.last_use <= item.last_use && !spared_by_programs(self.survey, folder, &look)(now);
            let key = item.key();
            if present.get(&key).is_some_and(is_unused) {
                if let Some(now) = present.remove(&key) {
                    self.take(Item { reason: item.reason, ..now }, cleared)?;
                }
            }
        }
        Ok(None)
    }

    /// Each session is checked by its own folder, not by reading the profile, so the lock is held for the deleting alone.
    fn clear_between(&self, at: usize, items: &[Item], cleared: &mut Cleared) -> Result<Option<String>, String> {
        let profile = &self.survey.profiles[at];
        let Some(_held) = hold_profile(&profile.path) else { return Ok(Some(NO_LOCK.to_string())) };
        if leads_elsewhere(&profile.path, &profile.real) {
            return Ok(Some(ELSEWHERE.to_string()));
        }
        let until = self.deadline.min(now_ms() + LOCK_HOLD_MS);
        for item in items {
            if now_ms() > until {
                return Ok(Some("its lock was given back to the builds; the next clearing carries on".to_string()));
            }
            if newest_of(&item.paths[0]) <= item.last_use {
                self.take(item.clone(), cleared)?;
            }
        }
        Ok(None)
    }

    /// Never recursively remove the live name. A build starting after the rename gets a new directory.
    fn clear_folder(&self, item: &Item, idle_since: f64, cleared: &mut Cleared) -> Result<Option<String>, String> {
        let folder = &self.survey.folders[item.folder];
        if let Some(busy) = whole_folder_busy(folder, &self.machine.look()) {
            return Ok(Some(busy));
        }
        let root = std::path::Path::new(folder.dir());
        let inside = self.survey.profiles.iter().filter(|profile| std::path::Path::new(&profile.path).starts_with(root));
        let mut locks = Vec::new();
        for profile in inside {
            if leads_elsewhere(&profile.path, &profile.real) {
                return Ok(Some(ELSEWHERE.to_string()));
            }
            let Some(held) = hold_profile(&profile.path) else { return Ok(Some(NO_LOCK.to_string())) };
            locks.push(held);
        }
        if locks.is_empty() {
            return Ok(Some(NO_LOCK.to_string()));
        }
        if touched_since(&item.paths[0], idle_since) || folder.whole_blocker(self.machine).is_some() {
            return Ok(Some("it changed since it was judged idle".to_string()));
        }
        if leads_elsewhere(folder.dir(), &folder.real) {
            return Ok(Some(ELSEWHERE.to_string()));
        }
        let aside = root.with_file_name(format!("target-sweep-{}-{}", std::process::id(), now_ms() as i64));
        if !matches!(aside.try_exists(), Ok(false)) {
            return Ok(Some("cannot reserve a sibling for clearing".into()));
        }
        let Some(path) = aside.to_str() else { return Ok(Some(ELSEWHERE.into())) };
        // If interrupted after the rename, the next idle pass revalidates the sibling from scratch.
        let ledger = crate::ledger::Ledger::of(self.machine.env);
        ledger.remember_folder(path);
        let moved = isolate(folder, || self.machine.look(), || {
            // Release our Windows lock handles only after the final process scan.
            #[cfg(windows)]
            drop(locks);
            std::fs::rename(root, &aside)
        });
        if let Err(why) = moved {
            ledger.forget_folder(path);
            return Ok(Some(why));
        }
        let mut isolated = item.clone();
        isolated.paths = vec![path.to_string()];
        let failed = cleared.failed;
        self.take(isolated, cleared)?;
        if cleared.failed == failed {
            ledger.forget_folder(path);
        }
        Ok(None)
    }

    /// Whole folders go first. An error means that a path was refused: nothing more is deleted.
    pub fn clear(&self, chosen: &[Item], idle_since: f64, present: &mut dyn FnMut(usize) -> Present) -> Result<Cleared, String> {
        let mut cleared = Cleared::default();
        for item in chosen.iter().filter(|item| item.kind == Kind::Folder) {
            if self.is_late() {
                break;
            }
            if let Some(reason) = self.clear_folder(item, idle_since, &mut cleared)? {
                cleared.blocked.push((item.folder, reason));
            }
        }
        let mut by_profile: Vec<(usize, Vec<Item>)> = Vec::new();
        for item in chosen {
            let Some(at) = item.profile else { continue };
            match by_profile.iter_mut().find(|(known, _)| *known == at) {
                Some((_, items)) => items.push(item.clone()),
                None => by_profile.push((at, vec![item.clone()])),
            }
        }
        for (at, items) in by_profile {
            if self.is_late() {
                break;
            }
            let reason = if items[0].between { self.clear_between(at, &items, &mut cleared)? } else { self.clear_profile(at, &items, present, &mut cleared)? };
            if let Some(reason) = reason {
                cleared.blocked.push((self.survey.profiles[at].folder, reason));
            }
        }
        Ok(cleared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::BuildDir;
    use crate::guard::Process;

    #[test]
    fn a_program_starting_after_the_idle_check_prevents_rename() {
        let dir = "/app/target".to_string();
        let build = BuildDir { dir: dir.clone(), primary: true, cargo: true, profiles: vec![], lanes: vec![] };
        let folder = Folder {
            build, real: dir.clone(), project: "app".into(), repo: "/app".into(), hold: None,
            in_cargo_folder: false, holds_spared: false, paths: vec![dir],
        };
        let latest = || Look {
            processes: Some(vec![Process::new(42, "game.exe", "/app/target/debug/game.exe", "")]),
            holds: Some(vec![]),
        };
        let result = isolate(&folder, latest, || panic!("renamed a running program"));
        assert!(result.is_err_and(|why| why.contains("program is running")));
    }
}
