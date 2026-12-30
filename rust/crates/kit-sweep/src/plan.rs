//! What may go from one drive, planned from the ledger so that few folders are read from the disk.
//!
//! A last use in the ledger is never later than the real one, and a unit built since is newer than all of them. So the oldest items
//! by the ledger are the oldest there are, once the folders they were chosen from are read again. A clearing does that under
//! cargo's lock.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::clear::Present;
use crate::guard::{in_use, Look};
use crate::inventory::{Item, Kind};
use crate::ledger::Ledger;
use crate::lock::held_by_cargo;
use crate::machine::{now_ms, Machine};
use crate::prune::{superseded_sessions, touched_since, tree_size};
use crate::stat::beneath;
use crate::survey::{measure, Measure, Read, Survey};

/// One run of the sweep.
pub struct Run<'a> {
    pub machine: &'a Machine<'a>,
    pub ledger: &'a Ledger,
    pub survey: &'a Survey,
    /// The processes and holds, taken once, when first asked for.
    pub look: OnceCell<Look>,
    pub now: f64,
    pub deadline: f64,
    /// Whole folders unused since then may go.
    pub idle_since: f64,
}

/// What a clearing tried or took already.
#[derive(Clone, Debug, Default)]
pub struct Taken {
    items: HashSet<(String, u64)>,
    pub dirs: Vec<String>,
}

impl Taken {
    /// A later use of the same item makes it a new one.
    pub fn add(&mut self, item: &Item) {
        self.items.insert(attempt(item));
    }

    fn has_dir(&self, dir: &str) -> bool {
        self.dirs.iter().any(|taken| dir == taken || dir.starts_with(&beneath(taken)))
    }
}

fn attempt(item: &Item) -> (String, u64) {
    (item.paths[0].clone(), item.last_use.to_bits())
}

/// The plan of one drive; profiles and folders are places in the survey.
pub struct Plan<'a> {
    run: &'a Run<'a>,
    profiles: Vec<usize>,
    pub folders: Vec<usize>,
    reads: HashMap<usize, Measure>,
    busy: RefCell<HashMap<usize, Option<String>>>,
}

impl<'a> Plan<'a> {
    pub fn new(run: &'a Run<'a>, profiles: Vec<usize>) -> Plan<'a> {
        let mut folders: Vec<usize> = Vec::new();
        for at in &profiles {
            let folder = run.survey.profiles[*at].folder;
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        Plan { run, profiles, folders, reads: HashMap::new(), busy: RefCell::default() }
    }

    fn is_late(&self) -> bool {
        now_ms() > self.run.deadline
    }

    fn is_open(&self, folder: usize) -> bool {
        self.run.survey.folders[folder].is_open()
    }

    fn of(&self, folder: usize) -> impl Iterator<Item = usize> + '_ {
        self.profiles.iter().copied().filter(move |at| self.run.survey.profiles[*at].folder == folder)
    }

    fn open_profiles(&self) -> Vec<usize> {
        self.profiles.iter().copied().filter(|at| self.is_open(self.run.survey.profiles[*at].folder)).collect()
    }

    fn read(&mut self, at: usize, level: Read, until: f64) {
        self.reads.insert(at, measure(self.run.ledger, self.run.survey, at, level, self.run.now, until));
    }

    /// Reads one profile folder now.
    pub fn refresh(&mut self, at: usize) -> Present {
        self.read(at, Read::Fresh, f64::INFINITY);
        self.reads[&at].items.iter().flatten().map(|item| (item.key(), item.clone())).collect()
    }

    fn look(&self) -> &Look {
        self.run.look.get_or_init(|| self.run.machine.look())
    }

    /// Why the folder is in use.
    fn busy(&self, folder: usize) -> Option<String> {
        if let Some(known) = self.busy.borrow().get(&folder) {
            return known.clone();
        }
        let survey = self.run.survey;
        let compiles = || survey.profiles.iter().filter(|profile| profile.folder == folder).any(|profile| held_by_cargo(&profile.path));
        let why = in_use(&survey.folders[folder], self.look()).or_else(|| compiles().then(|| "cargo is compiling in it".to_string()));
        self.busy.borrow_mut().insert(folder, why.clone());
        why
    }

    /// The same for a folder that was asked about already.
    pub fn found_busy(&self, folder: usize) -> Option<String> {
        self.busy.borrow().get(&folder).cloned().flatten()
    }

    /// The size of every profile folder, read again only where something was built since it was recorded; the ones recorded longest
    /// ago first.
    pub fn read_totals(&mut self, until: f64) {
        let known = |at: usize| measure(self.run.ledger, self.run.survey, at, Read::Known, self.run.now, until).at;
        let mut order: Vec<(f64, usize)> = self.profiles.iter().map(|at| (known(*at), *at)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, at) in order {
            self.read(at, Read::Total, until);
        }
    }

    /// The items of every profile folder that may be cleared, from the ledger; read only where it has none.
    pub fn read_items(&mut self) {
        for at in self.open_profiles() {
            if self.reads[&at].items.is_none() {
                self.read(at, Read::Items, self.run.deadline);
            }
        }
    }

    /// How many of those have no items because the deadline came first.
    pub fn unread(&self) -> usize {
        self.open_profiles().iter().filter(|at| self.reads[at].items.is_none()).count()
    }

    /// How many sizes are out of date because the deadline came first.
    pub fn stale(&self) -> usize {
        self.profiles.iter().filter(|at| self.reads[at].stale).count()
    }

    /// The bytes of the drive's build output.
    pub fn output(&self) -> u64 {
        self.profiles.iter().map(|at| self.reads[at].total).sum()
    }

    pub fn output_of(&self, folder: usize) -> u64 {
        self.of(folder).map(|at| self.reads[&at].total).sum()
    }

    /// How much of the folder cargo did not make, in things and bytes.
    pub fn kept(&self, folder: usize) -> (u64, u64) {
        self.of(folder).filter_map(|at| self.reads[&at].kept).fold((0, 0), |sum, kept| (sum.0 + kept.0, sum.1 + kept.1))
    }

    fn is_used_or_foreign(&self, at: usize) -> bool {
        let read = &self.reads[&at];
        read.foreign || read.newest.is_some_and(|newest| newest >= self.run.idle_since)
    }

    fn idle_folder(&mut self, folder: usize) -> Option<Item> {
        let survey = self.run.survey;
        let whole = &survey.folders[folder];
        if whole.build.primary {
            return None;
        }
        let below = beneath(whole.dir());
        let inside: Vec<usize> = self.folders.iter().copied().filter(|at| *at == folder || survey.folders[*at].dir().starts_with(&below)).collect();
        let own: Vec<usize> = inside.iter().flat_map(|at| self.of(*at)).collect();
        let is_used = |plan: &Plan| own.iter().any(|at| plan.is_used_or_foreign(*at));
        if !inside.iter().all(|at| self.is_open(*at)) || is_used(self) || inside.iter().any(|at| self.busy(*at).is_some()) {
            return None;
        }
        for at in &own {
            if self.reads[at].fresh {
                continue;
            }
            if self.is_late() {
                return None;
            }
            self.read(*at, Read::Fresh, self.run.deadline);
        }
        if is_used(self) || whole.whole_blocker(self.run.machine).is_some() || touched_since(whole.dir(), self.run.idle_since) {
            return None;
        }
        let last_use = own.iter().filter_map(|at| self.reads[at].newest).fold(0.0, f64::max);
        Some(Item { folder, ..Item::new(Kind::Folder, whole.dir(), vec![whole.dir().to_string()], tree_size(whole.dir()), last_use) })
    }

    /// The whole folders the idle rule takes: no primary target, made by cargo alone and unused since `idle_since`.
    pub fn idle_folders(&mut self) -> Vec<Item> {
        let open: Vec<usize> = self.folders.iter().copied().filter(|at| self.is_open(*at)).collect();
        let whole: Vec<Item> = open.into_iter().filter_map(|at| self.idle_folder(at)).collect();
        whole.iter().filter(|item| !whole.iter().any(|other| item.name.starts_with(&beneath(&other.name)))).cloned().collect()
    }

    /// The items that may be cleared and were not taken yet. A folder in use gives only its compile cache, marked `between`, and
    /// nothing while the processes or the build budget cannot be read.
    pub fn items(&self, taken: &Taken) -> Vec<Item> {
        let mut found = Vec::new();
        for folder in self.folders.iter().copied().filter(|at| self.is_open(*at) && !taken.has_dir(self.run.survey.folders[*at].dir())) {
            let items: Vec<Item> = self.of(folder).flat_map(|at| self.reads[&at].items.iter().flatten().cloned()).collect();
            if self.busy(folder).is_none() {
                found.extend(items);
            } else if self.look().processes.is_some() && self.look().holds.is_some() {
                found.extend(superseded_sessions(items, self.run.now).into_iter().map(|item| Item { between: true, ..item }));
            }
        }
        found.retain(|item| !taken.items.contains(&attempt(item)));
        found
    }

    /// Chooses until every profile folder it chose from was read in this run: the true ages of a preview.
    pub fn confirm(&mut self, choose: impl Fn(&Plan) -> Vec<Item>) -> Vec<Item> {
        loop {
            let chosen = choose(self);
            let next = chosen.iter().filter_map(|item| item.profile).find(|at| !self.reads[at].fresh);
            match next {
                Some(at) if !self.is_late() => drop(self.refresh(at)),
                _ => return chosen,
            }
        }
    }
}
