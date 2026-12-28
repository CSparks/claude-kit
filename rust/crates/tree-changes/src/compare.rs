//! The comparison of the tree before a call with the tree after it.

use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hook_core::Call;
use kit_base::paths::adopted;
use kit_base::tree_state::tree_state;
use kit_store::frameworks::turn_writes::index_blobs;
use kit_store::store_writes::verbs_left;
use kit_store::tickets::tool_write_ledger::tool_write_hashes;
use kit_store::tool_writes::{content_hash_variants, is_blob};

use crate::calls::{others_between, Baseline, Running};
use crate::commits::committed_since;
use crate::gitlinks::Gitlink;
use crate::leads::Kind;
use crate::tree::{self, Stamp, Tree};
use crate::{codex, turns_of};

/// How far a file's time may stand from the clock the call was timed by.
pub(crate) const CLOCK_SLACK_MS: i64 = 20;

const RECORD_WAIT: Duration = Duration::from_millis(30);

/// A file the call created or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub rel: String,
    /// The path it had before, when it only moved.
    pub from: Option<String>,
    /// Another writer may have made the change.
    pub shared: bool,
    /// [`Written::shared`], told of a build and a formatter too: the change is this call's only by the time it was made.
    pub doubted: bool,
}

/// A tracked file that is no longer there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    pub rel: String,
    pub shared: bool,
    pub doubted: bool,
}

#[derive(Clone, Debug)]
pub struct Changes {
    /// "" outside a repo.
    pub root: String,
    pub kind: Kind,
    pub start_ms: i64,
    /// Dirty for git now, and holding no text an Edit or Write left there.
    pub written: Vec<Written>,
    pub gone: Vec<Gone>,
    /// The same for files the call also committed, so git shows them no more.
    pub committed: Vec<Written>,
    pub committed_gone: Vec<Gone>,
    /// Guarded files of the work store this call changed, created or removed; it names their file or folder.
    pub store: Vec<String>,
    pub gitlinks: Vec<Gitlink>,
    /// The call names the project registry, and that file changed.
    pub registry: bool,
}

pub(crate) fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

/// The paths git shows as changed, both sides of a rename: the event's one `git status`.
fn dirty(root: &str, call: &Call) -> Result<HashSet<String>, String> {
    let state = tree_state(root, &call.env)?;
    Ok(state.iter().flat_map(|changed| [Some(&changed.path), changed.from.as_ref()]).flatten().cloned().collect())
}

/// `.gitattributes` words by which a file's bytes are not the ones git stores.
const REWRITTEN_FOR_GIT: &[&str] = &["filter", "ident", "working-tree-encoding"];

/// True when the index alone shows that git has every one of these files as changed: a written one is not in it or
/// differs from it, a gone one is in it. False leaves the question to git, for a file that equals the index can still be
/// staged and one the index does not hold can be either.
fn all_dirty(root: &str, written: &[String], gone: &[String], now: &Tree) -> bool {
    let read = |rel: &str| std::fs::read(format!("{root}/{rel}"));
    let attributes = now.keys().filter(|rel| rel.rsplit('/').next() == Some(".gitattributes"));
    if attributes.filter_map(|rel| read(rel).ok()).any(|bytes| {
        let text = String::from_utf8_lossy(&bytes);
        REWRITTEN_FOR_GIT.iter().any(|word| text.contains(word))
    }) {
        return false;
    }
    let Some(blobs) = index_blobs(root, written.iter().chain(gone).map(String::as_str)) else { return false };
    let differs = |rel: &String| blobs.get(rel.as_str()).is_none_or(|id| read(rel).is_ok_and(|bytes| !is_blob(&bytes, id)));
    gone.iter().all(|rel| blobs.contains_key(rel.as_str())) && written.iter().all(differs)
}

/// True when a command run in `dir` names the file: its name, and the folder it lies in unless the call runs there.
pub(crate) fn names(command: &str, dir: &str, rel: &str) -> bool {
    let command = command.to_lowercase();
    let rel = rel.to_lowercase();
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or("");
    let folder = parts.next().unwrap_or("");
    command.contains(name) && (command.contains(folder) || dir.to_lowercase().ends_with(&format!("/{folder}")))
}

struct Compared<'a> {
    running: &'a Running,
    call: &'a Call,
}

impl Compared<'_> {
    /// The time span in which a file with this stamp changed; the whole call for one that kept an older time or is gone.
    fn when(&self, stamp: Option<Stamp>) -> (i64, i64) {
        match stamp.map(|(_, at)| millis(at)) {
            Some(at) if at >= self.running.start_ms => ((at - CLOCK_SLACK_MS).max(self.running.start_ms), at + CLOCK_SLACK_MS),
            _ => (self.running.start_ms, self.call.clock.now_ms),
        }
    }

    /// Another call may have changed it. This one stands out when it alone names the file and no tool that rewrites
    /// source ran beside it.
    fn shared(&self, rel: &str, stamp: Option<Stamp>) -> bool {
        let (from, to) = self.when(stamp);
        let named = |running: &Running| names(&running.command, &running.dir, rel);
        let own = named(self.running);
        others_between(self.running, from, to).iter().any(|other| match other.kind {
            Kind::Reader | Kind::Builder => false,
            Kind::Rewriter => true,
            Kind::Unlisted => !own || named(other),
        })
    }

    /// The files that differ from `before`, and the ones it held that are gone.
    fn differ(&self, before: Option<&Tree>, now: &Tree) -> (Vec<String>, Vec<String>) {
        let since = self.running.start_ms - CLOCK_SLACK_MS;
        let changed = |(rel, stamp): &(&String, &Stamp)| match before {
            Some(before) => before.get(*rel) != Some(stamp),
            None => millis(stamp.1) >= since,
        };
        let written = now.iter().filter(changed).map(|(rel, _)| rel.clone()).collect();
        let gone = before.into_iter().flat_map(Tree::keys).filter(|rel| !now.contains_key(*rel)).cloned().collect();
        (written, gone)
    }

    /// The records of the store's verbs account for the whole change, whatever the command looked like.
    fn left_by_verbs(&self, rel: &str, before: Option<&Stamp>, now: Option<&Stamp>) -> bool {
        let packed = |stamp: Option<&Stamp>| stamp.and_then(|(size, at)| Some((*size, at.duration_since(UNIX_EPOCH).ok()?.as_nanos())));
        let path = format!("{}/{rel}", self.running.root);
        let turns = turns_of(self.call);
        let left = || verbs_left(&turns, &path, packed(before), packed(now), self.running.start_ms - CLOCK_SLACK_MS);
        // The landing stamp of this same event writes and then records: one that is between the two gets the time to finish.
        left() || {
            std::thread::sleep(RECORD_WAIT);
            left()
        }
    }

    /// The store files that differ and that only this call can have changed. Hooks and the verbs of other sessions write
    /// there all the time, so any call beside it leaves the change unexplained.
    fn store(&self, before: &Tree) -> Vec<String> {
        let now = tree::store_files(&self.running.root, &self.call.env);
        let (written, gone) = self.differ(Some(before), &now);
        let command = self.running.command.replace('\\', "/");
        let in_store = self.running.dir.contains("/.ai");
        let mut found: Vec<String> = written.into_iter().chain(gone).filter(|rel| {
            let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
            let (from, to) = self.when(now.get(rel).copied());
            let named = command.contains(name) || (folder != ".ai" && command.contains(&format!("{folder}/"))) || in_store;
            named && others_between(self.running, from, to).is_empty() && !self.left_by_verbs(rel, before.get(rel), now.get(rel))
        }).collect();
        found.sort();
        found
    }
}

impl Changes {
    pub(crate) fn of(running: &Running, before: &Baseline, call: &Call) -> Result<Changes, String> {
        let root = running.root.as_str();
        let compared = Compared { running, call };
        let mut changes = Changes {
            root: root.to_string(),
            kind: running.kind,
            start_ms: running.start_ms,
            written: Vec::new(),
            gone: Vec::new(),
            committed: Vec::new(),
            committed_gone: Vec::new(),
            store: before.store.as_ref().map(|store| compared.store(store)).unwrap_or_default(),
            gitlinks: before.links.iter().filter(|link| link.moved()).cloned().collect(),
            registry: before.registry.as_ref().is_some_and(|was| running.registry_now() != *was),
        };
        if !adopted(root) {
            return Ok(changes);
        }
        let now = tree::files(root, &call.env);
        let (mut written, mut gone) = compared.differ(before.files.as_deref(), &now);
        if !written.is_empty() {
            let known = tool_write_hashes(&turns_of(call), root);
            written.retain(|rel| !known.get(rel).is_some_and(|hashes| content_hash_variants(root, rel).iter().any(|hash| hashes.contains(hash))));
        }
        if written.is_empty() && gone.is_empty() {
            return Ok(changes);
        }
        written.sort();
        gone.sort();
        let dirty = if all_dirty(root, &written, &gone, &now) { None } else { Some(dirty(root, call)?) };
        let shown = |rel: &String| dirty.as_ref().is_none_or(|dirty| dirty.contains(rel));
        // A move keeps the file's size and time; an untracked file that moved leaves nothing git shows.
        let old = |rel: &String| before.files.as_ref().and_then(|files| files.get(rel)).filter(|(size, _)| *size > 0);
        let source_of = |rel: &String| gone.iter().find(|from| old(from).is_some() && old(from) == now.get(rel)).cloned();
        let (written, settled): (Vec<String>, Vec<String>) = written.into_iter().partition(shown);
        let (gone_shown, gone_settled): (Vec<String>, Vec<String>) = gone.iter().cloned().partition(shown);
        let committed = match running.log_length.get() {
            Some(&length) if !(settled.is_empty() && gone_settled.is_empty()) => committed_since(root, length, &call.env)?,
            _ => HashSet::new(),
        };
        let of_call = |rels: Vec<String>| rels.into_iter().filter(|rel| committed.contains(rel)).collect::<Vec<_>>();
        let (settled, gone_settled) = (of_call(settled), of_call(gone_settled));

        let judged = running.kind == Kind::Unlisted && [&written, &gone_shown, &settled, &gone_settled].iter().any(|rels| !rels.is_empty());
        let codex = judged && codex::worked_in(root, running.start_ms, &call.env);
        let shared = |rel: &str| judged && (codex || compared.shared(rel, now.get(rel).copied()));
        let doubted = |rel: &str| if judged { shared(rel) } else { compared.shared(rel, now.get(rel).copied()) };
        let written_of = |rels: Vec<String>| rels.into_iter().map(|rel| Written { from: source_of(&rel), shared: shared(&rel), doubted: doubted(&rel), rel }).collect();
        let gone_of = |rels: Vec<String>| rels.into_iter().map(|rel| Gone { shared: shared(&rel), doubted: doubted(&rel), rel }).collect();
        (changes.written, changes.committed) = (written_of(written), written_of(settled));
        (changes.gone, changes.committed_gone) = (gone_of(gone_shown), gone_of(gone_settled));
        Ok(changes)
    }
}
