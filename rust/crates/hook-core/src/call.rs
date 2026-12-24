//! One hook event as a check sees it: the payload and everything else the JavaScript took from its process.

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat, Utc};
use kit_base::jspath::{self, Style};
use kit_base::tree_state::{self, Changed};
use kit_base::{file_memo, hook_transcript, paths, repo_fs, subagent_id, Clock, Env};
use kit_store::exclusions;

use crate::payload::{Event, Payload};

/// Belongs to one event of one session. Nothing in it outlives the call, and a check keeps nothing of it.
#[derive(Clone, Debug)]
pub struct Call {
    pub payload: Payload,
    /// The session's environment. A program a check starts gets this one, never the service's.
    pub env: Env,
    /// The time the event arrived, the same for every check of the event.
    pub clock: Clock,
    /// The session's working directory: `process.cwd()` in the JavaScript. Absolute.
    pub cwd: String,
    /// The directory a shell command acts in when it opens with `cd`; empty for any other call.
    pub command_dir: String,
    /// The kit's own folder, the parent of `hooks/`, `scripts/` and `research/`.
    pub kit_root: String,
    /// When the check's time is up. The core sets it per check.
    pub deadline: Instant,
}

impl Call {
    pub fn event(&self) -> Event {
        self.payload.event()
    }

    /// The directory the event acts in: what `gitRoot()` with no argument starts from in the JavaScript.
    pub fn work_dir(&self) -> &str {
        if self.command_dir.is_empty() { &self.cwd } else { &self.command_dir }
    }

    /// The subagent the event belongs to, "" for the main thread.
    pub fn agent(&self) -> String {
        subagent_id::subagent_id(self.payload.value())
    }

    /// The transcript of the agent the event belongs to, "" when the payload names none.
    pub fn transcript(&self) -> String {
        hook_transcript::agent_transcript(self.payload.value())
    }

    /// The time of the event as `new Date().toISOString()` writes it.
    pub fn iso_now(&self) -> String {
        DateTime::<Utc>::from_timestamp_millis(self.clock.now_ms).unwrap_or_default().to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    /// The work tree the event acts in, "" when none. This and the facts below are learned once for all checks of the event.
    pub fn root(&self) -> String {
        paths::git_root(self.work_dir(), &self.env)
    }

    /// True when that repo has adopted the workflow.
    pub fn adopted(&self) -> bool {
        let root = self.root();
        self.env.once("adopted", &root, |_| paths::adopted(&root))
    }

    /// The commit HEAD names, "" when none.
    pub fn head(&self) -> String {
        let root = self.root();
        self.env.once("head", &root, |_| repo_fs::head_commit(&root))
    }

    /// The branch HEAD is on, "" when detached.
    pub fn branch(&self) -> String {
        let root = self.root();
        self.env.once("branch", &root, |_| repo_fs::branch(&root))
    }

    /// The changed and untracked files of the work tree: one `git status` however many checks ask. See
    /// [`tree_state::tree_state`] for what `Err` means.
    pub fn tree_state(&self) -> Result<Arc<Vec<Changed>>, String> {
        tree_state::tree_state(&self.root(), &self.env)
    }

    /// The text of a file another check may read too, `None` when it cannot be read.
    pub fn file_text(&self, path: &str) -> Option<Arc<str>> {
        file_memo::shared_text(path, &self.env)
    }

    /// The text of the repo's `.ai/config.yml`.
    pub fn config(&self) -> Option<Arc<str>> {
        self.file_text(&jspath::join(Style::native(), &[&self.root(), ".ai", "config.yml"]))
    }

    /// True when the repo exempts `file` from `check_id` (`.claude-kit-ignore.yaml`).
    pub fn excluded(&self, check_id: &str, file: &str) -> bool {
        let root = self.root();
        self.env.once("excluded", &format!("{check_id}\0{file}"), |_| exclusions::path_excluded(&root, check_id, file))
    }

    pub fn time_left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// True once the core has stopped waiting for this check. A check that loops or starts programs asks it between
    /// steps, and before a lasting write that comes after slow work, because nothing else stops it.
    pub fn time_is_up(&self) -> bool {
        self.time_left().is_zero()
    }
}
