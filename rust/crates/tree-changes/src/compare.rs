//! The comparison of the tree before a call with the tree after it.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::Call;
use kit_base::paths::adopted;
use kit_base::tree_state::tree_state;
use kit_store::tickets::tool_write_ledger::tool_write_hashes;
use kit_store::tool_writes::content_hash_variants;

use crate::calls::{others_between, Baseline, Running};
use crate::gitlinks::Gitlink;
use crate::leads::Kind;
use crate::tree::{self, Stamp, Tree};
use crate::{codex, turns_of};

/// How far a file's time may stand from the clock the call was timed by.
const CLOCK_SLACK_MS: i64 = 20;

/// A file the call created or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub rel: String,
    /// The path it had before, when it only moved.
    pub from: Option<String>,
    /// Another writer may have made the change.
    pub shared: bool,
}

/// A tracked file that is no longer there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    pub rel: String,
    pub shared: bool,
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
    /// Guarded files of the work store this call changed, created or removed; it names their file or folder.
    pub store: Vec<String>,
    pub gitlinks: Vec<Gitlink>,
    /// The call names the project registry, and that file changed.
    pub registry: bool,
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

/// The paths git shows as changed, both sides of a rename: the event's one `git status`.
fn dirty(root: &str, call: &Call) -> Result<HashSet<String>, String> {
    let state = tree_state(root, &call.env)?;
    Ok(state.iter().flat_map(|changed| [Some(&changed.path), changed.from.as_ref()]).flatten().cloned().collect())
}

/// True when the command names the file: its name, and the folder it lies in unless the call runs there.
fn names(running: &Running, rel: &str) -> bool {
    let command = running.command.to_lowercase();
    let rel = rel.to_lowercase();
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or("");
    let folder = parts.next().unwrap_or("");
    command.contains(name) && (command.contains(folder) || running.dir.to_lowercase().ends_with(&format!("/{folder}")))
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
        let own = names(self.running, rel);
        others_between(self.running, from, to).iter().any(|other| match other.kind {
            Kind::Reader | Kind::Builder => false,
            Kind::Rewriter => true,
            Kind::Unlisted => !own || names(other, rel),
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
            named && others_between(self.running, from, to).is_empty()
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
            store: before.store.as_ref().map(|store| compared.store(store)).unwrap_or_default(),
            gitlinks: before.links.iter().filter(|link| link.moved()).cloned().collect(),
            registry: running.names_registry() && running.registry_now() != before.registry,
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
        let dirty = dirty(root, call)?;
        // A move keeps the file's size and time; an untracked file that moved leaves nothing git shows.
        let old = |rel: &String| before.files.as_ref().and_then(|files| files.get(rel)).filter(|(size, _)| *size > 0);
        let source_of = |rel: &String| gone.iter().find(|from| old(from).is_some() && old(from) == now.get(rel)).cloned();
        written.retain(|rel| dirty.contains(rel));
        written.sort();
        let judged = running.kind == Kind::Unlisted && !(written.is_empty() && gone.is_empty());
        let codex = judged && codex::worked_in(root, running.start_ms, &call.env);
        let shared = |rel: &str| judged && (codex || compared.shared(rel, now.get(rel).copied()));
        changes.written = written.iter().map(|rel| Written { rel: rel.clone(), from: source_of(rel), shared: shared(rel) }).collect();
        gone.retain(|rel| dirty.contains(rel));
        gone.sort();
        changes.gone = gone.into_iter().map(|rel| Gone { shared: shared(&rel), rel }).collect();
        Ok(changes)
    }
}
