//! The environment of one hook call, read like Node's `process.env`: names ignore case on Windows. Home and temp
//! folders are derived from it the way `os.homedir()` and `os.tmpdir()` derive them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::event_facts::EventFacts;

/// What gives git another repository, work tree, index or object store than its folder does.
const GIT_PLACE: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CEILING_DIRECTORIES",
];

/// A clone counts its program starts together with the original, so a check's helper threads count for the check. It shares
/// the variables until one of the two changes any.
#[derive(Clone, Debug)]
pub struct Env {
    windows: bool,
    vars: Arc<BTreeMap<String, (String, String)>>,
    starts: Arc<AtomicU32>,
    facts: Option<Arc<EventFacts>>,
    until: Option<Instant>,
}

impl Default for Env {
    fn default() -> Self {
        Env::empty(cfg!(windows))
    }
}

impl Env {
    /// An environment with no variables; `windows` picks the name and folder rules.
    pub fn empty(windows: bool) -> Env {
        Env { windows, vars: Arc::default(), starts: Arc::default(), facts: None, until: None }
    }

    /// The environment of this process, for an entry point. Names or values that are not Unicode are read lossily.
    pub fn from_process() -> Env {
        let mut env = Env::default();
        for (name, value) in std::env::vars_os() {
            env.set(&name.to_string_lossy(), &value.to_string_lossy());
        }
        env
    }

    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Env {
        let mut env = Env::default();
        for (name, value) in pairs {
            env.set(name, value);
        }
        env
    }

    /// The environment of one event: its checks share what [`Env::once`] learned.
    pub fn for_event(&self) -> Env {
        Env { starts: Arc::default(), facts: Some(Arc::new(EventFacts::new())), ..self.clone() }
    }

    /// The same environment with a program count of its own, for one check.
    pub fn counted_apart(&self) -> Env {
        self.charged_to(&Arc::default())
    }

    /// The same environment, in which no program outlives `until`: the runner ends one, and all it started, there, and
    /// starts none after it.
    pub fn ending_by(&self, until: Instant) -> Env {
        Env { until: Some(until), ..self.clone() }
    }

    pub(crate) fn until(&self) -> Option<Instant> {
        self.until
    }

    pub(crate) fn charged_to(&self, starts: &Arc<AtomicU32>) -> Env {
        Env { starts: Arc::clone(starts), ..self.clone() }
    }

    pub(crate) fn facts(&self) -> Option<&EventFacts> {
        self.facts.as_deref()
    }

    /// For a git that must work on the repository of the folder it runs in, whatever the session points git at. A name the
    /// caller needs for its own call is set on the answer.
    pub fn git_by_folder(&self) -> Env {
        let mut env = self.clone();
        for name in GIT_PLACE {
            env.remove(name);
        }
        env
    }

    /// Programs started with this environment or a clone of it.
    pub fn starts(&self) -> u32 {
        self.starts.load(Ordering::SeqCst)
    }

    /// Programs started for facts the event's checks share.
    pub fn shared_starts(&self) -> u32 {
        self.facts().map_or(0, |facts| facts.starts.load(Ordering::SeqCst))
    }

    /// Counts one program. The runner does it; only code that starts one without the runner calls this.
    pub fn count_start(&self) {
        self.starts.fetch_add(1, Ordering::SeqCst);
    }

    fn key(&self, name: &str) -> String {
        if self.windows { name.to_uppercase() } else { name.to_string() }
    }

    pub fn is_windows(&self) -> bool {
        self.windows
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(&self.key(name)).map(|(_, value)| value.as_str())
    }

    /// The value when it is set and not empty, which is how JavaScript `env.X || other` reads it.
    pub fn non_empty(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|value| !value.is_empty())
    }

    pub fn set(&mut self, name: &str, value: &str) {
        let key = self.key(name);
        Arc::make_mut(&mut self.vars).insert(key, (name.to_string(), value.to_string()));
    }

    pub fn remove(&mut self, name: &str) {
        let key = self.key(name);
        Arc::make_mut(&mut self.vars).remove(&key);
    }

    /// Every variable under its original name, for a child process.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars.values().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    pub fn home_dir(&self) -> String {
        if !self.windows {
            return self.non_empty("HOME").unwrap_or("/").to_string();
        }
        if let Some(home) = self.non_empty("USERPROFILE") {
            return home.to_string();
        }
        format!("{}{}", self.get("HOMEDRIVE").unwrap_or(""), self.get("HOMEPATH").unwrap_or(""))
    }

    pub fn temp_dir(&self) -> String {
        if self.windows {
            let dir = self
                .non_empty("TEMP")
                .or_else(|| self.non_empty("TMP"))
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}\\temp", self.non_empty("SystemRoot").or_else(|| self.get("windir")).unwrap_or("")));
            return if dir.len() > 1 && dir.ends_with('\\') && !dir.ends_with(":\\") { dir[..dir.len() - 1].to_string() } else { dir };
        }
        let dir = ["TMPDIR", "TMP", "TEMP"].iter().find_map(|name| self.non_empty(name)).unwrap_or("/tmp");
        if dir.len() > 1 && dir.ends_with('/') { dir[..dir.len() - 1].to_string() } else { dir.to_string() }
    }
}
