//! SessionStart, PostToolUse (Bash|PowerShell): has what each Rust source embeds read off every caller's path, so no commit
//! reads them all. It runs in a repo that has no list and where HEAD moved since the list was made, in the project and in
//! its framework submodules. It says nothing; an event reads the end of HEAD's log and starts no program.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_file_rules::git_refs::git_dirs;
use hook_session_rules::framework_drift::safe_git::verified_git_dir;
use hook_session_rules::framework_pin::submodule::submodule_path;
use kit_background_facts::{Facts, Kind, Run, SHARED};
use kit_base::jspath::{self, Style};
use kit_store::frameworks::frameworks::frameworks_for;

use crate::embeds::fill;
use crate::holds;
use crate::repo::Repo;

pub const EMBED_LIST: &dyn Check = &EmbedList::with(&SHARED);

const NAME: &str = "embed-list";
const LIMIT_MS: u64 = 4 * 60_000;
/// One fact, its value the HEAD it was made at. An old list is as good as a new one while HEAD stays.
const KEPT: Kind = Kind { name: NAME, stale_after_ms: i64::MAX, limit_ms: LIMIT_MS };
const MOVED: Kind = Kind { name: NAME, stale_after_ms: 60_000, limit_ms: LIMIT_MS };
/// Holds the last line of a log.
const LOG_END: u64 = 4096;

pub struct EmbedList {
    facts: &'static Facts,
}

/// The commit HEAD moved to last, and what moved it: "commit: …", "pull: …", "checkout: …".
fn last_move(repo: &str) -> Option<(String, String)> {
    let mut log = File::open(jspath::join(Style::native(), &[&git_dirs(repo)?.own, "logs", "HEAD"])).ok()?;
    log.seek(SeekFrom::Start(log.metadata().ok()?.len().saturating_sub(LOG_END))).ok()?;
    let mut end = Vec::new();
    log.read_to_end(&mut end).ok()?;
    let end = String::from_utf8_lossy(&end);
    let (commits, action) = end.lines().last()?.split_once('\t')?;
    Some((commits.split(' ').nth(1)?.to_string(), action.to_string()))
}

impl EmbedList {
    pub const fn with(facts: &'static Facts) -> EmbedList {
        EmbedList { facts }
    }

    fn look(&self, call: &Call, repo: &str) {
        let Some((head, action)) = last_move(repo) else { return };
        let ask = |kind: &Kind| {
            let made_at = head.clone();
            let work = move |run: &Run| {
                if verified_git_dir(&run.repo) {
                    fill(&Repo::new(&run.repo, &run.env, Instant::now() + Duration::from_millis(run.left_ms())));
                }
                Some(made_at)
            };
            self.facts.ask(kind, repo, &call.env, call.clock.now_ms, work)
        };
        // A commit changes few sources, and the next one reads them itself.
        let is_own_commit = call.event() != Event::SessionStart && action.starts_with("commit");
        if ask(&KEPT).is_some_and(|known| known.value != head) && !is_own_commit {
            ask(&MOVED);
        }
    }
}

impl Check for EmbedList {
    fn name(&self) -> &'static str {
        NAME
    }

    fn check_id(&self) -> &'static str {
        NAME
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        if root.is_empty() || (call.event() != Event::SessionStart && !holds(call.payload.command(), "git")) {
            return Ok(Answer::pass());
        }
        let docs = jspath::join(Style::native(), &[&call.kit_root, "frameworks"]);
        let submodules = frameworks_for(&root, &docs).into_iter().filter_map(|framework| submodule_path(&root, &framework));
        for sub in submodules {
            self.look(call, &jspath::join(Style::native(), &[&root, &sub]));
        }
        self.look(call, &root);
        Ok(Answer::pass())
    }
}
