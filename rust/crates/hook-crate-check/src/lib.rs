//! PostToolUse (Bash|PowerShell), PreToolUse (SubagentHandback) and SubagentStop: the crate-check watch of a shared
//! checkout (hooks/crate-check.mjs, KIT-T1211). A finished cargo compile is recorded with the crates it covered; a failure
//! names the writer whose edit holds the failing file and marks the crate broken; a subagent handing back or ending with
//! an edited crate no check covered is told once. A call that compiles, lands or reads nothing leaves at once.

use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use hook_file_rules::broken_crates::{blocked_text, culprit_text, judged, mark_broken, package_crates, Failure, Marker, Markers, Writers};
use hook_file_rules::crate_checks::{
    cargo_compiles, committed_since, crate_dir_of, culprits, error_files, nudge_text, read_checks, record_check, record_private, record_sent,
    uncommitted_files, unverified_crates, CheckRecord, Culprit, Uncommitted, UnverifiedQuery,
};
use kit_base::jspath::{self, Style};
use kit_base::{local_files, paths};
use kit_broker::builds::detached_run::locate_run;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::checkout_holder::{holders_dir, Entry, Holders};
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::check_roots::{check_trees, submodule_paths};
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::tool_writes::writer_id;
use kit_store::turn_state::TurnStore;
use kit_store::unchecked_handbacks;
use regex::Regex;
use serde_json::Value;

mod landing_record;
mod outcome;
mod run_credits;

use outcome::Outcome;

pub const CHECK: &dyn Check = &CrateCheck { name: CHECK_ID };
/// The same watch at the hand-back, a line the JavaScript wiring never had.
pub const HANDBACK: &dyn Check = &CrateCheck { name: "crate-check-handback" };

const CHECK_ID: &str = "crate-check";
const AFTER_CALL_SLACK_MS: i64 = 30_000;
const SHARED_BUILD: &str = "A coordinator running the shared build does not lift this: a cargo check is still wanted, and a brief that forbids a build of the game does not forbid it. One that would queue past your run goes as `builds --run \"cargo check -p <crate>\" --out target/<file>`, which counts while it runs; any writer's check that began after your last edit and passed counts too.";

/// The line `builds` prints over a run it reports.
static RUN_SAID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^run (run-[0-9A-Za-z_-]+): ").expect("a fixed pattern"));

static RESULT_READ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s;&|(])builds(?:\.cmd|\.mjs)?\s+--result\s+(run-[0-9A-Za-z_-]+)").expect("a fixed pattern"));

pub struct CrateCheck {
    name: &'static str,
}

fn text_of(value: Option<&Value>) -> String {
    let joined = |parts: Vec<String>| parts.join("\n");
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => joined(items.iter().map(|v| text_of(Some(v))).collect()),
        Some(Value::Object(map)) => joined(map.values().map(|v| text_of(Some(v))).collect()),
        _ => String::new(),
    }
}

/// What the files hold that the command's output went to.
fn redirected(call: &Call, cwd: &str) -> String {
    let style = Style::native();
    let files = tree_changes::redirect_targets(call).into_iter().filter(|target| !target.starts_with('&'));
    files.filter_map(|target| local_files::read(&jspath::resolve(style, cwd, &[&target])).ok()).map(|bytes| format!("\n{}", String::from_utf8_lossy(&bytes))).collect()
}

/// A call's markers and the turn state they are attributed from.
struct Watch<'a> {
    call: &'a Call,
    turns: TurnStore,
    markers: Markers,
    root: String,
    writer: String,
}

impl Watch<'_> {
    fn record(&self, check: CheckRecord) {
        record_check(&self.turns, &self.root, &check, &self.call.env);
    }

    fn clear(&self, scope: &[String], checked_before: Option<i64>) {
        if !scope.is_empty() {
            self.markers.clear_covered(scope, checked_before, self.call.clock.now_ms);
        }
    }

    /// What the call printed: a failed call carries it as its error.
    fn said(&self) -> String {
        match self.call.event() {
            Event::PostToolUseFailure => self.call.payload.error().to_string(),
            _ => text_of(self.call.payload.tool_response()),
        }
    }

    /// The detached run a call reports: the one `builds --result <id>` read, or the one `builds --run` saw end.
    fn run_named(&self, command: &str) -> Option<String> {
        if let Some(found) = RESULT_READ.captures(command) {
            return Some(found[1].to_string());
        }
        if !command.contains("builds") || !cargo_compiles(command).is_empty() {
            return None;
        }
        RUN_SAID.captures(&self.said()).map(|found| found[1].to_string())
    }

    /// A green run credits its compiles; a failed one is judged from the output it saved.
    fn after_run(&self, id: &str, command: &str, shell: &str, start: &str) -> Option<String> {
        let env = &self.call.env;
        let (record, _) = locate_run(&command_cwd(command, start, None, shell, env), id, env);
        let record = record?;
        if record["status"] == "ended" && record["exit"] == 0 {
            let ran = record["command"].as_str().unwrap_or("");
            record_private(&self.turns, &self.root, &self.writer, ran, self.call.clock.now_ms, env);
        }
        if let Some(credit) = run_credits::run_credit(self.call, &record) {
            let (scope, ts) = (credit.scope.clone(), credit.ts);
            self.record(CheckRecord { writer: self.writer.clone(), ..credit });
            self.clear(&scope, Some(ts));
            return None;
        }
        let failure = run_credits::run_failure(&record)?;
        let scope = run_credits::scopes_of(self.call, &failure.command, &failure.cwd, "");
        self.broke(&failure.output, &failure.cwd, scope, true, false, false)
    }

    fn after_landing(&self, command: &str, shell: &str, start: &str) {
        if !landing_record::lands(command) {
            return;
        }
        let env = &self.call.env;
        let cwd = command_cwd(command, start, None, shell, env);
        landing_record::claim_landings(&self.turns, &paths::git_root(&cwd, env), command, &self.writer, self.call.clock.now_ms);
    }

    /// The output is one text for the whole call, so a failure in it fails every compile of the call.
    fn after_check(&self, command: &str, shell: &str, start: &str) -> Option<String> {
        let compiles = cargo_compiles(command);
        let env = &self.call.env;
        let Some(first) = compiles.first() else {
            // A filter that drops cargo's closing line counts as it does for the check record.
            let outcome = outcome::of(command, &self.said(), false, self.call.event() == Event::PostToolUseFailure);
            if matches!(outcome, Outcome::Passed | Outcome::Unproven) {
                record_private(&self.turns, &self.root, &self.writer, command, self.call.clock.now_ms, env);
            }
            return None;
        };
        let cwd = command_cwd(command, start, Some(first.at), shell, env);
        let mut output = self.said();
        let compile_only = compiles.iter().all(|c| c.compile_only);
        // A failure whose text went to a file is read from that file.
        if matches!(outcome::of(command, &output, compile_only, self.call.event() == Event::PostToolUseFailure), Outcome::Silent) {
            output.push_str(&redirected(self.call, &cwd));
        }
        let scope = run_credits::scopes_of(self.call, command, start, shell);
        let errored = self.call.event() == Event::PostToolUseFailure;
        // A call's own length reaches back over its wait; the slack covers the hooks that ran between its end and here.
        let from = self.call.payload.get("duration_ms").and_then(Value::as_i64).map(|ran| self.call.clock.now_ms - ran - AFTER_CALL_SLACK_MS);
        let green = CheckRecord { writer: self.writer.clone(), ts: self.call.clock.now_ms, ok: true, scope: scope.clone(), from, ..CheckRecord::default() };
        match outcome::of(command, &output, compile_only, errored) {
            Outcome::Passed => {
                self.record(green);
                self.clear(&scope, None);
                None
            }
            Outcome::Unproven => {
                self.record(CheckRecord { unproven: true, ..green });
                self.markers.clear_changed(&scope, self.call.clock.now_ms);
                None
            }
            Outcome::Silent => None,
            Outcome::Broke { failed, killed, locked } => self.broke(&output, &cwd, scope, failed, killed, locked),
        }
    }

    /// A failure is pinned only on the crates its diagnostics name; a check that did not finish condemns none.
    fn broke(&self, output: &str, cwd: &str, scope: Vec<String>, failed: bool, killed: bool, locked: bool) -> Option<String> {
        let now = self.call.clock.now_ms;
        let writer = self.writer.clone();
        let files = if failed { error_files(output, cwd) } else { Vec::new() };
        let crates = if failed && !locked { package_crates(output, &scope, &self.call.cwd) } else { Vec::new() };
        let (files, crates) = judged(output, &scope, files, crates);
        let mut failed_in: Vec<String> = Vec::new();
        for dir in crates.iter().cloned().chain(files.iter().map(|f| crate_dir_of(f))) {
            if !dir.is_empty() && !failed_in.contains(&dir) {
                failed_in.push(dir);
            }
        }
        let unfinished = killed || locked || failed_in.is_empty();
        let claimants = self.claimants(&files);
        let found = culprits(&files, &self.writer, &claimants, &|_, file| repo_relative(file, &self.call.env));
        let claimed = |file: &str| found.iter().any(|c| c.file == file);
        let theirs = !files.is_empty() && files.iter().all(|file| !self.has_edited(file) && (claimed(file) || self.left_uncommitted(file)));
        self.record(CheckRecord { writer, ts: now, ok: false, scope: scope.clone(), failed: Some(failed_in.clone()), unfinished, theirs, ..CheckRecord::default() });
        if failed_in.is_empty() {
            return None;
        }
        self.blame(output, &files, &crates, &scope, &found)
    }

    /// The live claims of the trees that hold these files.
    fn claimants(&self, files: &[String]) -> Vec<Entry> {
        let env = &self.call.env;
        let holders = Holders { dir: holders_dir(env) };
        let mut claimants = Vec::new();
        for file in files {
            let tree = paths::git_root_of_file(file, env);
            for mut claimant in holders.live_claimants(&tree, self.call.clock.now_ms, false).unwrap_or_default() {
                claimant.insert("tree".to_string(), Value::from(tree.clone()));
                claimants.push(claimant);
            }
        }
        claimants
    }

    /// Who is on record as having written `file`.
    fn writers_of(&self, file: &str) -> Vec<String> {
        let tree = paths::git_root_of_file(file, &self.call.env);
        let path = repo_relative(file, &self.call.env);
        let edits = self.turns.read_records(&tree, "toolwrites");
        edits.iter().filter(|edit| edit["p"].as_str() == Some(&path)).filter_map(|edit| edit["w"].as_str().map(str::to_string)).collect()
    }

    /// An edit of this writer's that landed and that no commit of the file has taken in since.
    fn has_edited(&self, file: &str) -> bool {
        let env = &self.call.env;
        let tree = paths::git_root_of_file(file, env);
        let path = repo_relative(file, env);
        self.turns.read_records(&tree, "toolwrites").iter().any(|edit| {
            edit["w"].as_str() == Some(&self.writer)
                && edit["p"].as_str() == Some(&path)
                && (edit["c"] == Value::Bool(true) || edit["h"].as_str() == Some(&content_hash_of(&tree, &path)))
                && !committed_since(&tree, &path, edit["ts"].as_i64().unwrap_or(0), env)
        })
    }

    /// A change no commit holds, on record as another writer's: its claim may have lapsed with its report.
    fn left_uncommitted(&self, file: &str) -> bool {
        let env = &self.call.env;
        let path = repo_relative(file, env).to_lowercase();
        !self.writers_of(file).is_empty() && uncommitted_files(&paths::git_root_of_file(file, env), env).is_some_and(|dirty| dirty.contains(&path))
    }

    /// Marks the failed crates and says who the writer waits on, `None` when it waits on nobody.
    fn blame(&self, output: &str, files: &[String], crates: &[String], scope: &[String], found: &[Culprit]) -> Option<String> {
        let env = &self.call.env;
        let now = self.call.clock.now_ms;
        let holders = Holders { dir: holders_dir(env) };
        let trees = check_trees(&self.root, env);
        let tree_of = |file: &str| paths::git_root_of_file(file, env);
        let failure = Failure { output, files, crates, scope, checker: Some(&self.writer), trees: &trees, tree_of: &tree_of, now_ms: now };
        let marked = mark_broken(&self.markers, &failure, &Writers { turns: &self.turns, holders: &holders, env });
        marked.iter().filter(|m| m.writer == self.writer).for_each(|m| self.markers.mark_told(m, &self.writer));
        let waited = if marked.is_empty() && files.is_empty() { self.markers.broken_in(scope, now) } else { marked };
        // A checker that may have broken the crate itself is not told to wait: its own notice reaches it.
        let attributed = |m: &Marker| !m.writer.is_empty() || !m.candidates.is_empty();
        let waits_on: Vec<Marker> = waited.into_iter().filter(|m| attributed(m) && !m.names(&self.writer)).collect();
        if found.is_empty() && waits_on.is_empty() {
            return None;
        }
        let lines: Vec<String> = found
            .iter()
            .map(|c| {
                let text = |key: &str, other: &'static str| c.claimant.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(other).to_string();
                let session = c.claimant.get("session").and_then(Value::as_str).unwrap_or("");
                format!("  {}: uncommitted edits of {} (agent {}, session {session})", c.file.replace('\\', "/"), text("label", "a live writer"), text("agent", "main thread"))
            })
            .collect();
        let claimed = if lines.is_empty() {
            String::new()
        } else {
            format!("Your cargo check failed in files another live writer has changed and not committed (check-id {CHECK_ID}, KIT-T1211):\n{}\nTell that writer (or your coordinator) now; the failure may not be yours.\n", lines.join("\n"))
        };
        let broken = if waits_on.is_empty() {
            String::new()
        } else {
            format!("Crates this failure waits on (KIT-T1245; `builds` lists every broken crate):\n{}\n", blocked_text(&waits_on, now))
        };
        Some(format!("\n{broken}{claimed}{}", exclude_footer(CHECK_ID, &self.call.transcript())))
    }

    /// The checkouts of this writer's records, found without git: the root, its superproject and their submodules.
    fn nearby_trees(&self) -> Vec<String> {
        let mut roots = vec![self.root.clone()];
        let parent = jspath::dirname(Style::native(), &self.root);
        let above = paths::git_root(&parent, &self.call.env);
        if !above.is_empty() && above != self.root {
            roots.push(above);
        }
        let below: Vec<String> = roots.iter().flat_map(|tree| submodule_paths(tree)).collect();
        roots.extend(below);
        roots
    }

    /// Nothing is owed unless this writer edited a Rust file or some crate is marked broken.
    fn nothing_watched(&self) -> bool {
        self.markers.read(self.call.clock.now_ms).is_empty()
            && !self.nearby_trees().iter().any(|tree| {
                self.turns.read_records(tree, "toolwrites").iter().any(|e| {
                    e["w"].as_str() == Some(&self.writer) && e["p"].as_str().is_some_and(|p| p.to_ascii_lowercase().ends_with(".rs"))
                })
            })
    }

    /// The report reaches the caller at the hand-back, so an unchecked edit holds it there: once for one set of crates,
    /// since a check can be unable to finish.
    fn at_hand_back(&self) -> Option<String> {
        if let Some(said) = self.at_stop() {
            let slot = format!("handback-held-{}", self.writer.replace('|', "-"));
            let held = Value::from(said.clone());
            if self.turns.read(&self.root, &slot).as_ref() != Some(&held) {
                self.turns.write(&self.root, &held, &slot);
                return Some(format!("\nYour report was not delivered (KIT-T2418). Run the check, then deliver it again. If the check cannot finish now, deliver it again and say in it that the crate is unchecked: the second delivery of the same state passes.\n{SHARED_BUILD}\n{said}"));
            }
        }
        self.name_unchecked();
        None
    }

    /// A report that goes out on a queued build, another writer's failure or a second delivery names no crate itself, so
    /// the coordinator is told which have no passed check (KIT-T2543).
    fn name_unchecked(&self) {
        if self.nothing_watched() {
            return;
        }
        let env = &self.call.env;
        let trees = check_trees(&self.root, env);
        let (ended, live) = run_credits::writer_credits(self.call, &trees, &self.writer);
        let mut checks = read_checks(&self.turns, &self.root, env);
        checks.retain(|check| check.ok);
        checks.extend(ended);
        let query = UnverifiedQuery { uncommitted: Uncommitted::Git, trees: &trees, writer: &self.writer, checks: &checks, not_after: i64::MAX, since: 0 };
        let open: Vec<String> = unverified_crates(&self.turns, &query, env).into_iter().map(|u| u.crate_dir.replace('\\', "/")).collect();
        if open.is_empty() {
            return;
        }
        let why = if live.is_empty() { "no check of it passed after the last edit" } else { "a build of it is still queued or running" };
        let runs = run_credits::live_run_files(self.call, &trees, &self.writer);
        unchecked_handbacks::note(&self.turns, &self.root, self.call.payload.session_id(), &self.call.agent(), &open, why, &runs);
    }

    fn at_stop(&self) -> Option<String> {
        if self.nothing_watched() {
            return None;
        }
        let env = &self.call.env;
        let now = self.call.clock.now_ms;
        let trees = check_trees(&self.root, env);
        let mut checks = read_checks(&self.turns, &self.root, env);
        let unverified_by = |checks: &[CheckRecord]| {
            let query = UnverifiedQuery { uncommitted: Uncommitted::Git, trees: &trees, writer: &self.writer, checks, not_after: i64::MAX, since: 0 };
            unverified_crates(&self.turns, &query, env)
        };
        // A run's credit is a green check: it can clear a crate and never condemn one, so with nothing to clear the
        // runs, whose scopes cost a cargo read for each workspace, are not asked.
        let mut unverified = unverified_by(&checks);
        if unverified.is_empty() && self.markers.read(now).is_empty() {
            return None;
        }
        let (ended, live) = run_credits::writer_credits(self.call, &trees, &self.writer);
        ended.iter().for_each(|run| self.clear(&run.scope, Some(run.ts)));
        if !unverified.is_empty() {
            checks.extend(ended);
            checks.extend(live);
            unverified = unverified_by(&checks);
        }
        let mut left = self.markers.broken_for(&self.writer, now);
        left.retain(|m| !m.is_anothers(&self.writer));
        if unverified.is_empty() && left.is_empty() {
            return None;
        }
        left.iter().for_each(|m| self.markers.mark_told(m, &self.writer));
        let mut said = Vec::new();
        if !unverified.is_empty() {
            said.push(nudge_text(&unverified));
        }
        if !left.is_empty() {
            said.push(culprit_text(&left, now));
        }
        Some(format!("\n{}\n{}", said.join("\n"), exclude_footer(CHECK_ID, &self.call.transcript())))
    }
}

fn hands_back(call: &Call) -> bool {
    call.event() == Event::PreToolUse && call.payload.tool_name() == "SubagentHandback"
}

/// A subagent's hand-back or first stop, or a command that may compile, land or read a run.
fn concerns(call: &Call) -> bool {
    if hands_back(call) {
        return !call.agent().is_empty();
    }
    if call.event() == Event::SubagentStop {
        return !call.payload.stop_hook_active() && !call.agent().is_empty();
    }
    let command = call.payload.command().to_ascii_lowercase();
    ["cargo", "builds", "land-patch"].iter().any(|word| command.contains(word))
}

impl Check for CrateCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    /// A finished compile asks cargo for the crates it covered and git for the checkouts; every other call starts
    /// nothing.
    fn budget_for(&self, call: &Call) -> Budget {
        if concerns(call) { Budget { ms: 4000, starts: 4 } } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        if !concerns(call) {
            return Ok(Answer::pass());
        }
        let stopping = call.event() == Event::SubagentStop;
        let command = call.payload.command();
        let session = call.payload.session_id();
        if session.is_empty() || !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        if call.excluded(CHECK_ID, &root) {
            return Ok(Answer::pass());
        }
        let watch = Watch { call, turns: tree_changes::turns_of(call), markers: Markers::of(&call.env), root, writer: writer_id(session, &call.agent()) };
        let said = if hands_back(call) {
            watch.at_hand_back()
        } else if stopping {
            watch.at_stop()
        } else {
            let shell = shell_of_tool(call.payload.tool_name());
            let start = Some(call.payload.cwd()).filter(|c| !c.is_empty()).unwrap_or(&call.cwd);
            record_sent(&watch.turns, &watch.root, &watch.writer, command, call.clock.now_ms, &call.env);
            if let Some(id) = watch.run_named(command) {
                return Ok(watch.after_run(&id, command, shell, start).map_or_else(Answer::pass, Answer::refuse));
            }
            watch.after_landing(command, shell, start);
            watch.after_check(command, shell, start)
        };
        Ok(said.map_or_else(Answer::pass, Answer::refuse))
    }
}
