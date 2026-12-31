//! Every build folder of this machine and what each profile folder holds.

use std::collections::HashSet;

use kit_base::jspath::{self, Style};
use kit_broker::builds::drives::Drive;
use serde_json::{json, Map, Value};

use crate::discover::{build_dir_at, find_build_dirs, walkable, BuildDir};
use crate::guard::within;
use crate::holds::Hold;
use crate::inventory::{inventory, profile_state, Item};
use crate::last_use::access_times_work;
use crate::ledger::Ledger;
use crate::machine::{now_ms, Machine};
use crate::safety::whole_dir_blocker;
use crate::spared::Spared;
use crate::stat::{exists, join};

const MS_PER_MINUTE: f64 = 60_000.0;
const PROBE_FRESH_MS: f64 = 7.0 * 24.0 * 60.0 * MS_PER_MINUTE;
const MEASURE_AGAIN_MS: f64 = 10.0 * MS_PER_MINUTE;
/// The note of when each folder was last walked.
const WALKED: &str = "walked";

/// Where a sweep looks, and what it leaves alone.
pub struct Scope {
    pub roots: Vec<String>,
    pub spared: Spared,
}

/// One build folder, a lane of another one too.
#[derive(Clone, Debug)]
pub struct Folder {
    pub build: BuildDir,
    pub real: String,
    pub project: String,
    pub repo: String,
    /// The hold on it or on anything of its profile folders.
    pub hold: Option<Hold>,
    /// It is a lane of a build folder of cargo's.
    pub in_cargo_folder: bool,
    /// Something excluded or held lies in it, or a profile folder that could not be judged.
    pub holds_spared: bool,
    /// Every path the folder and its profiles are known by.
    pub paths: Vec<String>,
}

/// One profile folder, on the drive its files are on.
#[derive(Clone, Debug)]
pub struct Profile {
    pub path: String,
    pub real: String,
    pub drive: Drive,
    pub folder: usize,
}

/// `Profile::folder` is a place in `folders`.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub folders: Vec<Folder>,
    pub profiles: Vec<Profile>,
}

/// When the folders under the roots were last walked.
#[derive(Clone, Debug)]
pub struct Walks {
    at: Map<String, Value>,
    pieces: Vec<String>,
    pub never: usize,
    pub oldest: Option<f64>,
}

impl Folder {
    pub fn dir(&self) -> &str {
        &self.build.dir
    }

    /// A build folder of cargo's by its signature; any other is measured and never cleared.
    pub fn is_open(&self) -> bool {
        self.build.cargo && self.hold.is_none()
    }

    /// Why it may not be deleted whole.
    pub fn whole_blocker(&self, machine: &Machine) -> Option<String> {
        if self.holds_spared {
            return Some("a folder the sweep leaves alone lies in it".to_string());
        }
        whole_dir_blocker(&self.build, &self.repo, self.in_cargo_folder, machine.env)
    }
}

impl Scope {
    /// A root that is a project or a build folder is walked in one piece, any other one by one through the folders in it.
    pub fn walks(&self, ledger: &Ledger) -> Walks {
        let at = ledger.note(WALKED).and_then(|note| note.as_object().cloned()).unwrap_or_default();
        let is_whole = |root: &str| exists(&join(root, ".git")) || build_dir_at(root).is_some();
        let pieces_of = |root: &String| if is_whole(root) { vec![root.clone()] } else { walkable(root) };
        let pieces: Vec<String> = self.roots.iter().filter(|root| exists(root)).flat_map(pieces_of).filter(|dir| !self.spared.excludes_path(dir)).collect();
        let times: Vec<f64> = pieces.iter().filter_map(|dir| at.get(dir)?.as_f64()).filter(|time| *time != 0.0).collect();
        Walks { never: pieces.len() - times.len(), oldest: times.iter().copied().reduce(f64::min), at, pieces }
    }

    /// Finds the build folders under the roots and remembers them; true when every folder was walked. It is slow on a spinning
    /// disk, so the folders walked longest ago go first and a walk that `deadline` ends is carried on by the next.
    pub fn walk(&self, ledger: &Ledger, deadline: f64) -> bool {
        let Walks { mut at, pieces, .. } = self.walks(ledger);
        let walked_at = |at: &Map<String, Value>, piece: &String| at.get(piece).and_then(Value::as_f64).unwrap_or(0.0);
        let mut order = pieces.clone();
        order.sort_by(|a, b| walked_at(&at, a).total_cmp(&walked_at(&at, b)));
        let mut walked = 0;
        for piece in order {
            if now_ms() > deadline {
                break;
            }
            // The walk follows no link, so a folder's real path differs from the written one only where the piece's does.
            let real = jspath::nearest_real(&piece);
            let is_spared = |dir: &str| self.spared.excludes(&[dir.to_string(), dir.replacen(&piece, &real, 1)]);
            for found in find_build_dirs(&piece, &is_spared) {
                ledger.remember_folder(&found.dir);
            }
            at.insert(piece, now_ms().into());
            walked += 1;
        }
        at.retain(|dir, _| exists(dir));
        ledger.write_note(WALKED, &Value::Object(at));
        walked == pieces.len()
    }

    /// The project a build folder belongs to: its name and its folder.
    fn project_of(&self, dir: &str) -> (String, String) {
        let style = Style::native();
        let root = self.roots.iter().find(|root| within(dir, root));
        let below = root.map_or_else(String::new, |root| jspath::relative(style, root, dir));
        let inner = below.split_once(style.sep()).map(|(first, _)| first);
        let path = match (root, inner) {
            (Some(root), Some(first)) if !exists(&join(root, ".git")) => return (first.to_string(), join(root, first)),
            (Some(root), Some(_)) => root.clone(),
            _ => jspath::dirname(style, dir),
        };
        (jspath::basename(style, &path).to_string(), path)
    }

    /// The remembered folders that still are build folders.
    pub fn survey(&self, ledger: &Ledger, machine: &Machine) -> Survey {
        let mut found = Survey::default();
        let mut seen = HashSet::new();
        for dir in ledger.known_folders() {
            if self.spared.excludes_path(&dir) {
                continue;
            }
            match build_dir_at(&dir) {
                Some(build) => self.add(&build, false, machine, &mut seen, &mut found),
                None => ledger.forget_folder(&dir),
            }
        }
        found
    }

    /// Adds the folder and its lanes, but for what is excluded or cannot be followed to its real place. A profile folder that is
    /// passed over keeps the folder from going whole.
    fn add(&self, build: &BuildDir, in_cargo_folder: bool, machine: &Machine, seen: &mut HashSet<String>, found: &mut Survey) {
        let Some(real) = jspath::realpath(&build.dir) else { return };
        let mut paths = vec![build.dir.clone(), real.clone()];
        if self.spared.excludes(&paths) {
            return;
        }
        if seen.insert(build.dir.clone()) {
            let folder = found.folders.len();
            let followed = |path: &String| {
                let real = jspath::realpath(path)?;
                let is_ours = !self.spared.excludes_any_of(&[path.clone(), real.clone()]);
                is_ours.then_some(Profile { path: path.clone(), real, drive: machine.drive_of(path)?, folder })
            };
            let profiles: Vec<Profile> = build.profiles.iter().filter_map(followed).collect();
            let holds_spared = profiles.len() < build.profiles.len() || self.spared.is_in(&paths);
            let of_profiles: Vec<String> = profiles.iter().flat_map(|profile| [profile.path.clone(), profile.real.clone()]).collect();
            let hold = self.spared.hold_on(&paths).or_else(|| self.spared.hold_in(&of_profiles));
            paths.extend(of_profiles);
            let mut known = HashSet::new();
            paths.retain(|path| known.insert(path.clone()));
            let (project, repo) = self.project_of(&build.dir);
            found.folders.push(Folder { build: build.clone(), real, project, repo, hold, in_cargo_folder, holds_spared, paths });
            found.profiles.extend(profiles);
        }
        for lane in &build.lanes {
            self.add(lane, build.cargo, machine, seen, found);
        }
    }
}

/// How much must be known of a profile folder. Reading one takes up to a minute on a spinning disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// The ledger's record as it is.
    Known,
    /// The size: the ledger's while nothing was built into the folder since, or it was read minutes ago.
    Total,
    /// The items as last recorded, however old: [`crate::plan`] says why that is safe.
    Items,
    /// The folder itself, whatever the deadline.
    Fresh,
}

#[derive(Clone, Debug, Default)]
pub struct Measure {
    pub at: f64,
    pub total: u64,
    /// The last use of anything in it.
    pub newest: Option<f64>,
    /// It holds something cargo did not provably make.
    pub foreign: bool,
    /// How much of that, in things and bytes.
    pub kept: Option<(u64, u64)>,
    pub items: Option<Vec<Item>>,
    /// The deadline came before the folder was read again.
    pub stale: bool,
    /// Read from the folder itself just now.
    pub fresh: bool,
}

fn recorded(known: Option<&Value>) -> Measure {
    let Some(known) = known else { return Measure::default() };
    let kept = known["kept"]["count"].as_u64().zip(known["kept"]["bytes"].as_u64());
    Measure {
        at: known["at"].as_f64().unwrap_or(0.0),
        total: known["total"].as_u64().unwrap_or(0),
        newest: known["newest"].as_f64(),
        foreign: known["foreign"] == true,
        kept,
        ..Measure::default()
    }
}

/// Tried once a week on each drive, in a folder the sweep may write to. `None` = it could not be tried, so no last use is known.
fn access_times_on(ledger: &Ledger, profile: &Profile, is_open: bool, now: f64) -> Option<bool> {
    let drive = ledger.drive(&profile.drive.id);
    let known = drive["accessTimes"].as_bool();
    let is_recent = drive["probedAt"].as_f64().is_some_and(|at| now - at < PROBE_FRESH_MS);
    if (known.is_some() && is_recent) || !is_open {
        return Some(known.unwrap_or(true));
    }
    let works = access_times_work(&profile.path);
    if let Some(works) = works {
        ledger.patch_drive(&profile.drive.id, json!({ "accessTimes": works, "probedAt": now }));
    }
    works
}

/// Nothing but [`Read::Fresh`] reads a folder after `deadline`.
pub fn measure(ledger: &Ledger, survey: &Survey, at: usize, level: Read, now: f64, deadline: f64) -> Measure {
    let profile = &survey.profiles[at];
    let folder = &survey.folders[profile.folder];
    let known = ledger.measure(&profile.path);
    let record = recorded(known.as_ref());
    if level == Read::Known {
        return record;
    }
    let owned = |items: Vec<Item>| items.into_iter().map(|item| Item { profile: Some(at), folder: profile.folder, ..item }).collect::<Vec<_>>();
    let state = profile_state(&profile.path);
    let current = known.is_some_and(|known| known["state"] == state.as_str() || now - record.at < MEASURE_AGAIN_MS);
    if level == Read::Total && current {
        return record;
    }
    let items = if level == Read::Items { ledger.items(&profile.path).map(owned) } else { None };
    if items.is_some() || (level != Read::Fresh && now_ms() > deadline) {
        return Measure { items, stale: !current, ..record };
    }
    let access_times = access_times_on(ledger, profile, folder.is_open(), now);
    let read = inventory(&profile.path, access_times != Some(false), &ledger.sizes(&profile.path));
    let strange = read.kept.iter().filter(|kept| !kept.cargo).fold((0, 0), |(count, bytes), kept| (count + 1, bytes + kept.bytes));
    let newest = if access_times.is_none() { now } else { read.items.iter().fold(0.0, |newest, item| item.last_use.max(newest)) };
    let written = json!({
        "folder": folder.dir(), "project": folder.project, "drive": profile.drive.id, "total": read.total, "state": state, "at": now,
        "held": folder.hold.is_some(), "foreign": strange.0 > 0, "kept": { "count": strange.0, "bytes": strange.1 }, "newest": newest,
    });
    ledger.write_measure(&profile.path, written, &read.sizes, access_times.map(|_| read.items.as_slice()));
    let items = if access_times.is_none() { Vec::new() } else { read.items };
    Measure { at: now, total: read.total, newest: Some(newest), foreign: strange.0 > 0, kept: Some(strange), items: Some(owned(items)), stale: false, fresh: true }
}
