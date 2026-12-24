//! PreToolUse and PostToolUse (Bash, PowerShell): a hand write of source, caught by its effect (hooks/hand-write-detect.mjs).
//! Pre keeps a snapshot of the dirty files, the ignore state and HEAD; Post compares the tree with it. A source file the call
//! created or changed joins the session's hand-write ledger unless an Edit, a Write, git or a Codex patch accounts for it.

mod codex_rollouts;
mod codex_writes;
mod history_blobs;
mod read_only_line;
mod restore_tree_call;
mod restored_content;
mod settle_writes;
mod timeout;
mod tree;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::{gate_dry_flag::is_gate_dry_run, local_path::is_local, paths};
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::hand_writes::{add_hand_writes, hold_remedy, is_post_event, note_codex_accounted, snapshot_slot, withdraw_hand_writes};
use kit_store::hook_limits::hook_limit_ms;
use kit_store::tool_writes::{last_save_was_tool_write, tool_write_proves, writer_id};
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::{json, Map, Value};

use crate::codex_rollouts::Rollouts;
use crate::codex_writes::{codex_accounts, codex_busy, Before, CODEX_POLL_MS, CODEX_SETTLE_MAX_MS};
use crate::restored_content::{restored_sources, restores_last_tool_write, Restoring};
use crate::settle_writes::{has_pending_prediction, settle_ms_from_env, settle_owned, SETTLE_POLL_MS};
use crate::tree::Tree;

pub const CHECK: &dyn Check = &HandWriteDetect;

const CHECK_ID: &str = "source-shell-write";
const SHOWN_MAX: usize = 10;
/// The longest a blame waits for the record of the save it is about.
const LATE_RECORD_MS: u64 = 6000;
/// What is left of the hook's time after its waits, for the checks and the report.
const REPORT_RESERVE_MS: f64 = 4000.0;

/// Tells apart the flags of two calls that share a snapshot slot, which the process id cannot in a resident process.
static CALLS: AtomicU64 = AtomicU64::new(0);
/// The owner stays `slot:number`, as the JavaScript writes it: the process id, then the call's place in the process.
const CALLS_PER_PROCESS: u64 = 1_000_000;

pub struct HandWriteDetect;

impl Check for HandWriteDetect {
    fn name(&self) -> &'static str {
        "hand-write-detect"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let session = call.payload.session_id();
        if session.is_empty() {
            return Ok(Answer::pass());
        }
        // A network or device path is never opened: the session's own folder stands in for a command's.
        let dir = [call.work_dir(), &call.cwd].into_iter().find(|dir| is_local(dir, Style::native()));
        let Some(dir) = dir else { return Ok(unjudged(call, "its folder is on a network or device path, which the check does not open")) };
        let root = paths::git_root(dir, &call.env);
        if root.is_empty() {
            return Ok(no_root(call, dir));
        }
        if !paths::adopted(&root) {
            return Ok(Answer::pass());
        }
        let call_id = match call.payload.tool_use_id() {
            "" => "call",
            id => id,
        };
        let run = Run { call, turns: turns_of(call), root, session, slot: snapshot_slot(session, call_id), started: Instant::now() };
        Ok(if is_post_event(call.payload.value()) { run.post() } else { run.pre() })
    }

    fn at_limit(&self, call: &Call) -> Answer {
        timeout::at_limit(call)
    }
}

pub(crate) fn turns_of(call: &Call) -> TurnStore {
    TurnStore { dir: state_dir(&call.env, user_id()), uid: user_id(), dry_run: is_gate_dry_run(&call.env) }
}

/// A check that cannot complete refuses.
fn unjudged(call: &Call, reason: &str) -> Answer {
    Answer::refuse(format!(
        "\nHAND WRITE CHECK: this shell call could not be checked for hand-written source (check-id {CHECK_ID}): {reason}\n  The check could not complete, and a check that cannot complete refuses. Look at the working tree (git status), then re-run the\n  call; a source file it changed by hand must be re-saved through Edit or Write.\n{}",
        exclude_footer(CHECK_ID, &call.transcript())
    ))
}

/// No root found: no repository there, or git could not say. The second refuses when a `.ai` folder stands above `dir`.
fn no_root(call: &Call, dir: &str) -> Answer {
    match paths::git_root_of_file_checked(&jspath::join(Style::native(), &[dir, "x"]), &call.env) {
        Err(reason) if std::path::Path::new(dir).ancestors().any(|at| at.join(".ai").is_dir()) => unjudged(call, &reason),
        _ => Answer::pass(),
    }
}

#[cfg(unix)]
fn user_id() -> Option<u32> {
    // SAFETY: getuid reads the process's user id and cannot fail.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn user_id() -> Option<u32> {
    None
}

struct Run<'a> {
    call: &'a Call,
    turns: TurnStore,
    root: String,
    session: &'a str,
    slot: String,
    started: Instant,
}

/// What Post knows of the call it judges.
struct Judged<'a> {
    files: Map<String, Value>,
    head: &'a str,
    since: i64,
    command: &'a str,
    owner: String,
}

impl Run<'_> {
    /// `Date.now()`: the event's time and what has passed since.
    fn now_ms(&self) -> i64 {
        self.call.clock.now_ms + self.started.elapsed().as_millis() as i64
    }

    /// The part of `wanted` ms that still fits before the report has to start.
    fn left(&self, wanted: u64) -> Duration {
        let limit = hook_limit_ms("hand-write-detect.mjs", &self.call.env);
        let reserve = Duration::from_millis(REPORT_RESERVE_MS.min(limit / 2.0).max(0.0) as u64);
        self.call.time_left().saturating_sub(reserve).min(Duration::from_millis(wanted))
    }

    fn tree(&self) -> Tree<'_> {
        Tree { call: self.call, turns: &self.turns, root: &self.root }
    }

    /// A snapshot git could not take names no file: the check refuses what it cannot judge.
    fn could_not_complete(&self, reason: &str) -> Answer {
        unjudged(self.call, reason)
    }

    fn pre(&self) -> Answer {
        let tree = self.tree();
        // A call that cannot write source takes no snapshot, so no tree scan sits in front of a reader, a kit verb or a build.
        if tree.is_inert(self.call.payload.command()) {
            return Answer::pass();
        }
        let mut snapshot = match tree.snapshot() {
            Ok(taken) => taken,
            Err(reason) => Map::from_iter([("failed".to_string(), Value::from(reason))]),
        };
        snapshot.insert("ts".into(), json!(self.now_ms()));
        snapshot.insert("canWrite".into(), Value::Bool(true));
        self.turns.write(&self.root, &Value::Object(snapshot), &self.slot);
        if !self.turns.dry_run && self.turns.read(&self.root, &self.slot).is_none() {
            let folder = &self.turns.dir;
            return self.could_not_complete(&format!("its snapshot cannot be kept: the turn state folder ({folder}) is missing, a link, or another user's"));
        }
        Answer::pass()
    }

    fn post(&self) -> Answer {
        // The snapshot stays until the comparison is over: a check ended before then leaves the call unjudged.
        let Some(before) = self.turns.read(&self.root, &self.slot) else {
            let kept = self.turns.slot_names(&self.root, &self.slot).contains(&self.slot);
            return if kept { self.could_not_complete("its snapshot cannot be read") } else { Answer::pass() };
        };
        let tree = self.tree();
        let command = self.call.payload.command();
        if let Some(failed) = before.get("failed").and_then(Value::as_str).filter(|reason| !reason.is_empty()) {
            self.turns.clear(&self.root, &self.slot);
            return if tree.is_inert(command) { Answer::pass() } else { self.could_not_complete(failed) };
        }
        let judged = Judged {
            since: before.get("ts").and_then(Value::as_f64).map(|ts| ts as i64).filter(|&ts| ts != 0).unwrap_or_else(|| self.now_ms()),
            head: before.get("head").and_then(Value::as_str).unwrap_or(""),
            files: before.get("files").and_then(Value::as_object).cloned().unwrap_or_default(),
            command,
            // The flags are this call's own, so a call running beside it can withdraw none of them, nor this one theirs.
            owner: format!("{}:{}", self.slot, u64::from(std::process::id()) * CALLS_PER_PROCESS + CALLS.fetch_add(1, Ordering::Relaxed) % CALLS_PER_PROCESS),
        };
        let candidates: Vec<String> = match tree.hand_written(&before, &judged.files, command, judged.head) {
            Ok(changed) => changed.into_iter().filter(|rel| !path_excluded(&self.root, CHECK_ID, rel)).collect(),
            Err(reason) => return self.could_not_complete(&reason),
        };
        // Ledgered before any wait: a check ended at its time limit leaves every file it had not cleared refused at commit.
        add_hand_writes(&self.turns, &self.root, self.session, &candidates, self.now_ms(), &judged.owner);

        let written = self.judge(&candidates, &judged);
        if self.call.time_is_up() {
            return timeout::at_limit(self.call);
        }
        self.turns.clear(&self.root, &self.slot);
        if written.is_empty() {
            return Answer::pass();
        }
        // Flagged again at the report, so a confirmation that arrived during the waits lapses nothing.
        add_hand_writes(&self.turns, &self.root, self.session, &written, self.now_ms(), &judged.owner);
        self.report(&written, judged.since)
    }

    /// The files of `candidates` nothing accounts for. Every file it clears is withdrawn from the ledger; past its time
    /// the check writes no more, and what it flagged stays flagged.
    fn judge(&self, candidates: &[String], judged: &Judged) -> Vec<String> {
        let (turns, root, env) = (&self.turns, self.root.as_str(), &self.call.env);
        let since = judged.since;
        let caller = writer_id(self.session, &self.call.agent());
        let tool_wrote = |rel: &str| tool_write_proves(turns, root, rel, since, &[content_hash_of(root, rel)], &caller, true);
        let awaits = |rel: &str| has_pending_prediction(turns, root, rel, &content_hash_of(root, rel), since);
        let settle_ms = settle_ms_from_env(env);

        let unowned = settle_owned(candidates, &awaits, &tool_wrote, self.left(settle_ms), SETTLE_POLL_MS);
        if self.call.time_is_up() {
            return Vec::new();
        }
        let restoring = Restoring { turns, root, session: self.session, cwd: &self.call.cwd, env, now_ms: self.now_ms() };
        let restored = restored_sources(&restoring, &unowned, judged.command);
        let unrestored: Vec<String> = unowned
            .into_iter()
            .filter(|rel| !restored.contains(rel) && !restores_last_tool_write(turns, root, rel, env) && !last_save_was_tool_write(turns, root, rel))
            .collect();
        let hand = self.tree().unmoved(&unrestored);
        self.withdraw(candidates, &hand, &judged.owner);

        // A Codex record lies where this call could have written it, so it silences the block and leaves the file ledgered.
        let rollouts = Rollouts::new(env);
        let codex_wrote = |rel: &str| {
            let before = Before { since, signature: judged.files.get(rel), head: judged.head };
            codex_accounts(&rollouts, root, rel, &before, env)
        };
        let busy = |_: &str| codex_busy(&rollouts, root, since);
        let unaccounted = settle_owned(&hand, &busy, &codex_wrote, self.left(settle_ms.min(CODEX_SETTLE_MAX_MS)), CODEX_POLL_MS);
        if self.call.time_is_up() {
            return Vec::new();
        }
        let accounted: Vec<String> = hand.iter().filter(|rel| !unaccounted.contains(rel)).cloned().collect();
        note_codex_accounted(turns, root, self.session, &accounted, &judged.owner);

        // A writer's recorder can land seconds after the file, with no prediction to say it is coming. A file with a
        // prediction has had its wait.
        let coming = |rel: &str| !awaits(rel);
        let saved = |rel: &str| last_save_was_tool_write(turns, root, rel);
        let written = settle_owned(&unaccounted, &coming, &saved, self.left(settle_ms.min(LATE_RECORD_MS)), SETTLE_POLL_MS);
        if self.call.time_is_up() {
            return Vec::new();
        }
        self.withdraw(&unaccounted, &written, &judged.owner);
        written
    }

    fn withdraw(&self, from: &[String], kept: &[String], owner: &str) {
        let cleared: Vec<String> = from.iter().filter(|rel| !kept.contains(rel)).cloned().collect();
        withdraw_hand_writes(&self.turns, &self.root, self.session, &cleared, owner);
    }

    fn report(&self, written: &[String], since: i64) -> Answer {
        let shown = &written[..written.len().min(SHOWN_MAX)];
        let listed: Vec<String> = shown.iter().map(|file| format!("  {file}")).collect();
        let more = match written.len() - shown.len() {
            0 => String::new(),
            rest => format!("\n  +{rest} more"),
        };
        let codex = codex_busy(&Rollouts::new(&self.call.env), &self.root, since);
        let codex_line = if codex { "\n  A Codex session is writing in this checkout: a listed file this call did not write is its file." } else { "" };
        let remedy: Vec<String> = hold_remedy(codex).iter().map(|line| format!("  {line}")).collect();
        Answer::refuse(format!(
            "\nHAND WRITE: this shell call changed source by hand (check-id {CHECK_ID}, KIT-T706):\n{}{more}{codex_line}\n  Source changes through Edit and Write, where the pre-write gate checks file length, comment prose and literals.\n{}\n  Generated output a tool writes (cargo, a formatter, a codegen) is not a hand write: run the tool.\n{}",
            listed.join("\n"),
            remedy.join("\n"),
            exclude_footer(CHECK_ID, &self.call.transcript())
        ))
    }
}
