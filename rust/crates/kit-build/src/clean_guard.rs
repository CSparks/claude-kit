//! `cargo clean` is refused while another live session or writer uses the folder it would delete.
//!
//! Users of a folder are read from the kit's own records: the holders and file claims of the checkout, its superproject and
//! its submodules, their `builds --run` records still running, and the builds and test runs that hold cores. A target folder
//! outside every source tree is used only by a running build that records it. A record that cannot be read refuses the clean,
//! as do an alias and a folder that cargo does not tell.
//!
//! Not seen: a cargo started without the shim, a program run from the folder by hand, and a session that wrote nothing in the
//! checkout inside the holder window, holds no cores and has no `builds --run` going.

use std::io::{Error, ErrorKind};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::paths::git_root_of_file_checked;
use kit_base::{local_files, Env};
use kit_broker::builds::detached_run::runs_dir;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::build_slot_store::{live_holds, UNREADABLE};
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_store::agent_claims::{describe_writer, same_writer};
use kit_store::checkout_holder::{holders_dir, Entry, Holders};
use kit_store::frameworks::check_roots::outermost_root;
use kit_store::tool_writes::{same_writer_id, writer_agent, writer_id, writer_session};
use regex::Regex;
use serde_json::{json, Value};

use crate::clean_line::{Cargo, Read, PLAIN};
use crate::machine::now_ms;
use crate::refusals::{comparable, source_root};
use crate::run::WRITER_ENV;

const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";
const RUNNING: &str = "running";
const MS_PER_S: f64 = 1000.0;
static SUBMODULE_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mR)^\s*path\s*=\s*(.+?)\s*$").expect("fixed pattern"));

fn said(error: Error) -> String {
    error.to_string()
}

fn real(path: &str, cwd: &str) -> String {
    let full = jspath::resolve(Style::native(), cwd, &[path]);
    comparable(&jspath::realpath(&full).unwrap_or(full))
}

/// The folders the clean deletes, and the checkouts whose live writers may be using them.
struct Reach {
    folders: Vec<String>,
    trees: Vec<String>,
}

struct Clean<'a> {
    /// The command line with its aliases written out.
    line: &'a [String],
    cwd: &'a str,
    cargo: &'a str,
    env: &'a Env,
}

impl Clean<'_> {
    fn within(&self, path: &str, folder: &str) -> bool {
        !path.is_empty() && format!("{}/", real(path, self.cwd)).starts_with(&format!("{}/", real(folder, self.cwd)))
    }

    fn checkout_of(&self, path: &str) -> Read<String> {
        let root = git_root_of_file_checked(path, self.env)?;
        Ok(if root.is_empty() { source_root(path).unwrap_or_default() } else { root })
    }

    /// A checkout with its superproject and submodules: one workspace's target folder serves them all.
    fn related(&self, tree: String) -> Read<Vec<String>> {
        if tree.is_empty() {
            return Ok(Vec::new());
        }
        let top = outermost_root(&tree, self.env);
        let mut trees = vec![tree];
        match local_files::read(&jspath::join(Style::native(), &[&top, ".gitmodules"])) {
            Ok(bytes) => trees.extend(SUBMODULE_PATH.captures_iter(&String::from_utf8_lossy(&bytes)).map(|found| format!("{top}/{}", &found[1]))),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(said(error)),
        }
        trees.push(top);
        Ok(trees)
    }

    fn reach(&self) -> Read<Reach> {
        let found = Cargo { program: self.cargo, cwd: self.cwd, env: self.env }.folders(self.line)?;
        let folders: Vec<String> = found.deleted.iter().map(|folder| jspath::resolve(Style::native(), self.cwd, &[folder])).collect();
        let mut trees = Vec::new();
        if !found.is_named {
            trees = self.related(self.checkout_of(&found.workspace)?)?;
            if self.within(self.cwd, &found.workspace) {
                trees.extend(self.related(self.checkout_of(self.cwd)?)?);
            }
        }
        for folder in folders.iter().filter(|folder| source_root(folder).is_some()) {
            trees.extend(self.related(self.checkout_of(folder)?)?);
        }
        Ok(Reach { folders, trees })
    }

    fn users(&self, caller: &str) -> Read<Vec<String>> {
        let Reach { folders, trees } = self.reach()?;
        let (session, agent, now) = (writer_session(caller), writer_agent(caller), now_ms());
        let is_callers = |writer: &str| !writer.is_empty() && !session.is_empty() && same_writer_id(writer, caller);
        let holders = Holders { dir: holders_dir(self.env) };
        let mut names: Vec<String> = Vec::new();
        for (at, tree) in trees.iter().enumerate() {
            if trees[..at].contains(tree) {
                continue;
            }
            for claimant in holders.live_claimants(tree, now, true).map_err(said)? {
                if !same_writer(&claimant, session, agent) || claimant.get("session").and_then(Value::as_str) != Some(session) {
                    names.push(format!("{}, with changes in {tree}", describe_writer(&claimant)));
                }
            }
            for holder in holders.live_holders(tree, now, true).map_err(said)? {
                let holder = Value::Object(holder);
                if text(&holder, "session") != session {
                    let label = Some(text(&holder, "label")).filter(|label| !label.is_empty()).unwrap_or("writer");
                    names.push(format!("the {label} of session {}, writing in {tree}", text(&holder, "session")));
                }
            }
            for run in live_runs(tree, now)?.iter().filter(|run| !is_callers(text(run, "writer"))) {
                names.push(format!("{}, with run {} in progress: {}", writer_name(text(run, "writer")), text(run, "id"), text(run, "command")));
            }
        }
        for hold in live_holds(&slot_dir(self.env), now).map_err(said)? {
            // Nothing is known of a half-written hold, so its build may be using the folder.
            if hold.get(UNREADABLE).is_some() {
                names.push(format!("a hold record still being written ({})", text(&hold, "name")));
                continue;
            }
            // A hold with no target folder on record is matched by its working folder alone.
            let is_deleted = ["targetDir", "buildDir"].iter().any(|key| {
                let built = text(&hold, key);
                !built.is_empty() && folders.iter().any(|folder| self.within(built, folder) || self.within(folder, built))
            });
            if !is_callers(text(&hold, "writer")) && (is_deleted || trees.iter().any(|tree| self.within(text(&hold, "cwd"), tree))) {
                names.push(format!("{}, running pid {} \"{}\"", writer_name(text(&hold, "writer")), hold["pid"], text(&hold, "label")));
            }
        }
        let mut seen = std::collections::HashSet::new();
        names.retain(|name| seen.insert(name.clone()));
        Ok(names)
    }
}

fn writer_name(writer: &str) -> String {
    if writer.is_empty() {
        return "an unnamed writer".to_string();
    }
    let entry: Entry = [("session", writer_session(writer)), ("agent", writer_agent(writer))].into_iter().map(|(key, value)| (key.to_string(), json!(value))).collect();
    describe_writer(&entry)
}

/// The `builds --run` records of a checkout still running. A run queues for at most its limit and then runs for at most its
/// limit, apart from its turn for a build folder (`waitedS`), so an older record was left by a worker that died.
fn live_runs(tree: &str, now_ms: i64) -> Read<Vec<Value>> {
    let entries = match local_files::entries(&runs_dir(tree)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(said(error)),
    };
    let mut live = Vec::new();
    for entry in entries {
        let path = entry.path().to_string_lossy().into_owned();
        if !path.ends_with(".json") {
            continue;
        }
        let run: Value = serde_json::from_slice(&local_files::read(&path).map_err(said)?).map_err(|error| format!("{path}: {error}"))?;
        let seconds = |key: &str| run[key].as_f64().unwrap_or(0.0);
        let lasts_ms = (2.0 * seconds("limitS") + seconds("waitedS")) * MS_PER_S;
        if text(&run, "status") == RUNNING && date_parse(text(&run, "startedAt")).is_some_and(|started| ((now_ms - started) as f64) < lasts_ms) {
            live.push(run);
        }
    }
    Ok(live)
}

fn refusal(why: &[String]) -> String {
    let head = "[clean-guard] refused: cargo clean deletes built programs other writers may be running (KIT-T2222).".to_string();
    let tail = [
        "Ask that session or writer first, or wait until it is done. For a build timing, set a private CARGO_TARGET_DIR outside",
        "the checkout: a new empty folder is a cold build and needs no clean.",
        "error: [clean-guard] NOT CLEANED: nothing was deleted.",
    ];
    [head].into_iter().chain(why.iter().cloned()).chain(tail.map(str::to_string)).collect::<Vec<_>>().join("\n")
}

/// Why `cargo <args>` may not run: it is a clean, whatever alias it goes by, of a folder in use, or nobody can tell. `None` when
/// it may. `cargo` is the real one, asked for the aliases and the folders.
pub fn clean_refusal(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Option<String> {
    let line = match (Cargo { program: cargo, cwd, env }).clean(args) {
        Ok(line) => line?,
        Err(why) => {
            let ways = [format!("Write a clean so: {PLAIN}."), "Write any other command with its options behind it: cargo <command> <options>.".to_string()];
            return Some(refusal(&[[format!("Cannot tell whether this command is a clean, or of which folder, so it is not run: {why}")].as_slice(), &ways].concat()));
        }
    };
    let writer = env.get(WRITER_ENV).unwrap_or("");
    let session = Some(writer_session(writer)).filter(|session| !session.is_empty()).or_else(|| env.non_empty(SESSION_ENV)).unwrap_or("");
    match (Clean { line: &line, cwd, cargo, env }).users(&writer_id(session, writer_agent(writer))) {
        Ok(users) if users.is_empty() => None,
        Ok(users) => Some(refusal(&[vec!["In use by:".to_string()], users.iter().map(|name| format!("  {name}")).collect()].concat())),
        Err(why) => Some(refusal(&[format!("Cannot tell whether another session is using this folder, so it is not cleaned: {why}")])),
    }
}
