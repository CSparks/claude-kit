//! One `t` command line: its options, the store it acts in, and the verb that answers it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use kit_base::excluded_trees::{excluded_roots, refusal};
use kit_base::jspath::{self, Style};
use kit_store::board;
use kit_store::cache::fill::{hydrate, Wanted};
use kit_store::command::{Answer, Call, Stop, MISUSED};
use kit_store::dispatch::framework_scope::{consumes_framework, FRAMEWORK_PROJECT};
use kit_store::framework_store::project_store_root;
use kit_store::registry::{read_registry, registry_path, Registry};
use kit_store::tickets::id_utils::read_id_config;
use kit_store::tickets::item_lookup::Asker;
use kit_store::unbounded::resolve_store_root;
use kit_store::unserved;
use serde_json::{json, Value};

use crate::args::{self, Flags};
use crate::pattern::pattern;
use crate::{usage, verbs};

/// The verbs whose first word is the id of an item that is there.
const ID_VERBS: [&str; 15] =
    ["notes", "edit", "status", "tick", "untick", "criterion", "link", "unlink", "files", "comment", "ack", "asked", "ask", "resolve", "revise"];

/// A command under way.
pub struct Task<'a> {
    pub call: &'a Call,
    pub registry: Registry,
    pub flags: Flags,
    /// The words after the verb that are no option.
    pub rest: Vec<String>,
    /// The project whose store it acts in.
    pub root: String,
    /// What it has printed.
    out: Answer,
}

pub type Done = Result<(), Stop>;

/// An error of the store code, as the command reports one.
pub fn thrown(said: impl std::fmt::Display) -> Stop {
    Stop::failed(format!("t: {said}"))
}

impl Task<'_> {
    pub fn ai(&self) -> String {
        jspath::join(Style::native(), &[&self.root, ".ai"])
    }

    pub fn say(&mut self, line: impl std::fmt::Display) {
        self.out.stdout.push_str(&format!("{line}\n"));
    }

    pub fn warn(&mut self, line: impl std::fmt::Display) {
        self.out.stderr.push_str(&format!("{line}\n"));
    }

    pub fn word(&self, at: usize) -> &str {
        self.rest.get(at).map_or("", String::as_str)
    }

    /// The words from `at` on, as one text.
    pub fn words(&self, at: usize) -> String {
        self.rest.get(at..).unwrap_or_default().join(" ")
    }

    /// The text of the file `--file` names, `None` without one.
    pub fn file_text(&self) -> Result<Option<String>, Stop> {
        self.flags.text("file").map(|path| self.call.text(path)).transpose().map_err(thrown)
    }

    pub fn relative(&self, path: &str) -> String {
        jspath::relative(Style::native(), &self.root, path)
    }

    /// The file of the item `id` of any kind, in this store or the one its key names.
    pub fn item_path(&self, id: &str) -> Option<String> {
        let Call { env, cwd, kit_root, .. } = self.call;
        Asker { env, cwd, kit_root, registry: &self.registry }.find(id, &self.root)
    }

    /// Brings the database level with the store before a question to it, which reports a database it cannot use itself.
    pub fn level(&self) {
        let _ = hydrate(&self.call.env, &self.call.kit_root, &Wanted { root: Some(&self.root), ..Wanted::default() });
    }

    /// Brings the database and the generated views level. The item is written by now, so a failure is told and is no error.
    pub fn refresh(&mut self) {
        self.refresh_at(&self.root.clone());
    }

    /// [`Task::refresh`] for the project at `root`.
    pub fn refresh_at(&mut self, root: &str) {
        if let Err(why) = board::rebuild(&self.call.env, &self.call.kit_root, root) {
            self.warn(format!("t: the item is written; the board index failed: {}", why.lines().next().unwrap_or_default()));
        }
    }
}

impl<'a> Task<'a> {
    /// One that no command line of `t` asked for.
    pub fn inner(call: &'a Call, registry: Registry, root: &str, flags: Flags) -> Task<'a> {
        Task { call, registry, flags, rest: Vec::new(), root: root.to_string(), out: Answer::default() }
    }

    pub fn into_answer(self) -> Answer {
        self.out
    }
}

/// The refusal of a command started in a folder where the kit is off.
pub fn refused(command: &str, call: &Call, registry: &Registry) -> Option<Answer> {
    let excluded = excluded_roots(&json!({ "excluded": Value::Array(registry.excluded.clone()) }));
    refusal(command, &call.cwd, &excluded).map(|said| Answer { code: MISUSED, stderr: said, ..Answer::default() })
}

/// The line, once in a while, on a session whose checks do not run; "" otherwise.
pub fn unserved_line(call: &Call) -> String {
    unserved::notice(&call.env).map_or_else(String::new, |notice| format!("{notice}\n"))
}

/// The project key of an id, "" when it is none.
fn id_key(token: &str) -> &str {
    pattern!(r"^([A-Za-z][A-Za-z0-9]*)-[A-Za-z]?\d+").captures(token).and_then(|found| found.get(1)).map_or("", |key| key.as_str())
}

/// The key the ids of a project start with.
pub fn key_of(root: &str) -> String {
    read_id_config(Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key
}

/// The framework's store for an id that carries its key, asked from a game that uses it; `root` for every other id.
fn store_for_id(root: String, id: &str, call: &Call, registry: &Registry, registry_file: &str) -> String {
    let key = id_key(id);
    if key.is_empty() || key_of(&root) == key || !consumes_framework(&root, &call.kit_root) {
        return root;
    }
    project_store_root(FRAMEWORK_PROJECT, registry, registry_file).filter(|framework| key_of(framework) == key).unwrap_or(root)
}

/// One writer at a time in each store, among the calls of this process.
pub fn turn(root: &str) -> Arc<Mutex<()>> {
    static TURNS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(turns.entry(jspath::slashed(root).to_lowercase()).or_default())
}

fn ended(mut out: Answer, stop: Stop) -> Option<Answer> {
    let Stop::Ended { code, said } = stop else { return None };
    out.stderr.push_str(&said);
    Some(Answer { code, ..out })
}

/// The answer to one `t` command line, or `None` when `scripts/t.mjs` has to answer it. `None` leaves nothing written.
pub fn run(call: &Call) -> Option<Answer> {
    let registry_file = registry_path(&call.env);
    let registry = read_registry(&registry_file);
    if let Some(refused) = refused("t", call, &registry) {
        return Some(refused);
    }
    let mut out = Answer::default();
    let (flags, words) = match args::parse(&call.args) {
        Ok(parsed) => parsed,
        Err(said) => return ended(out, Stop::misused(said)),
    };
    let mut words = words.into_iter();
    let (verb, rest): (_, Vec<String>) = (words.next(), words.collect());
    if call.args.iter().any(|arg| arg == "--help" || arg == "-h") {
        out.stdout = format!("{}\n", usage::ALL);
        return Some(out);
    }
    let Some(verb) = verb else { return ended(out, Stop::misused(usage::ALL)) };
    out.stderr = unserved_line(call);
    let root = match flags.text("root") {
        Some(root) => call.resolve(root),
        None => {
            let nearest = resolve_store_root(&call.cwd, &call.env).unwrap_or_else(|| call.cwd.clone());
            let id = rest.first().map_or("", String::as_str);
            if ID_VERBS.contains(&verb.as_str()) { store_for_id(nearest, id, call, &registry, &registry_file) } else { nearest }
        }
    };
    let turn = turn(&root);
    let _held = turn.lock().unwrap_or_else(PoisonError::into_inner);
    let mut task = Task { call, registry, flags, rest, root, out };
    match verbs::act(&verb, &mut task) {
        Ok(()) => Some(task.out),
        Err(stop) => ended(task.out, stop),
    }
}
