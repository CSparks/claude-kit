//! No write lands in the files a running build is compiling (hooks/lib/build-write-hold.mjs, KIT-T1114).
//!
//! `unreachable` is `isUnreachableSource` (hooks/lib/unreachable-source.mjs), a layer above this crate: the hook passes it.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::{Clock, Env};
use kit_shell::shell_segments::to_path;
use kit_store::tool_writes::writer_session;
use serde_json::Value;

use super::admitted_edit;
use super::build_slot_dir::{queue_dir, slot_dir};
use super::build_slot_store::{alive, live_holds, names_in, read_rec, UNREADABLE};
use super::cargo_scope_dirs::{held_crates, in_scope, is_of_dependency, scope_via};
use super::cargo_targets::{package_dir, test_file_unread};
use super::edit_place;
use super::iso_time::date_parse;
use super::test_module::is_only_in_tests;
use super::wait_limits::{HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S};
use super::write_window::{self as window, kind, Place};
use crate::build_globs::is_build_input;
use crate::build_wrap::shimmed_command;
use crate::builds::batch_refusal::BATCH_REFUSAL_S;
use crate::builds::build_run::shim_dir;
use crate::js_value;

pub(super) const TESTING_PHASE: &str = "running";
const MS_PER_SECOND: u64 = 1000;

/// One hook call: where it runs, its clock, and the check this crate cannot make itself.
#[derive(Clone, Copy)]
pub struct HoldContext<'a> {
    pub cwd: &'a str,
    pub env: &'a Env,
    pub kit_root: &'a str,
    pub now_ms: i64,
    pub unreachable: &'a dyn Fn(&str) -> bool,
}

impl<'a> HoldContext<'a> {
    fn place(&self) -> Place<'a> {
        Place { cwd: self.cwd, env: self.env }
    }

    fn resolved(&self, file: &str) -> String {
        jspath::resolve(Style::native(), self.cwd, &[&to_path(file, self.env)])
    }
}

/// `${value}`.
fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| "undefined".to_string(), js_value::string)
}

/// The text of `value` when it is truthy.
fn truthy_text(value: Option<&Value>) -> Option<String> {
    value.filter(|v| js_value::truthy(Some(v))).map(js_value::string)
}

pub(super) fn stamp(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_str).and_then(date_parse)
}

/// Whether a write to `file` could be one a running build reads: a build input some module chain reaches.
pub fn is_held_kind(file: &str, at: HoldContext) -> bool {
    let path = at.resolved(file);
    is_build_input(&path) && !(at.unreachable)(&path)
}

/// A hold still being written: nothing is known of it, so it holds every build input.
pub(super) fn is_unreadable(hold: &Value) -> bool {
    hold.get(UNREADABLE).and_then(Value::as_bool) == Some(true)
}

fn compiles(hold: &Value, path: &str, at: HoldContext) -> bool {
    if is_unreadable(hold) {
        return true;
    }
    if hold.get("phase").and_then(Value::as_str) == Some(TESTING_PHASE) {
        return false;
    }
    let Some(scope) = hold.get("scope").and_then(Value::as_array) else { return false };
    let scope: Vec<&str> = scope.iter().filter_map(Value::as_str).collect();
    in_scope(path, &scope) && !test_file_unread(path, hold.get("targets")) && !is_test_of_dependency(path, hold, at)
}

/// Whether the build of `hold` has the crate of `path` as a dependency alone, and `path` is of that crate's own tests.
fn is_test_of_dependency(path: &str, hold: &Value, at: HoldContext) -> bool {
    package_dir(path).is_some_and(|package| is_of_dependency(path, &package, hold.get("scopeVia"))) && is_only_in_tests(path, at.now_ms, at.env)
}

/// Of `holds`, one that lets an edit of `file` in though its build compiles the crate: the file is of the crate's tests.
pub fn hold_beside_tests<'a>(file: &str, holds: &'a [Value], at: HoldContext) -> Option<&'a Value> {
    let path = at.resolved(file);
    holds.iter().find(|hold| !is_unreadable(hold) && is_test_of_dependency(&path, hold, at))
}

/// Every live hold whose build is compiling `file`, whoever started it. `holds` stands in for the slot folder's.
pub fn compiling_holds(file: &str, holds: Option<&[Value]>, at: HoldContext) -> io::Result<Vec<Value>> {
    let path = at.resolved(file);
    if !is_build_input(&path) {
        return Ok(Vec::new());
    }
    let mut live = match holds {
        Some(holds) => holds.to_vec(),
        None => live_holds(&slot_dir(at.env), at.now_ms)?,
    };
    live.retain(|h| compiles(h, &path, at));
    // `unreachable` reads the whole crate, so it is asked only about a file a build holds.
    if !live.is_empty() && (at.unreachable)(&path) {
        live.clear();
    }
    Ok(live)
}

/// A writer that names a session but no agent is that session's own build and never refuses an agent of the session.
fn same_session_agentless(hold_writer: &str, writer: &str) -> bool {
    let agentless = hold_writer.strip_suffix('|').is_some_and(|session| !session.is_empty() && !session.contains('|'));
    agentless && writer_session(hold_writer) == writer_session(writer)
}

pub(super) fn is_other_writer(hold: &Value, writer: &str) -> bool {
    let holder = truthy_text(hold.get("writer")).unwrap_or_default();
    is_unreadable(hold) || (holder != writer && !same_session_agentless(&holder, writer))
}

/// Whether a queued build of another writer that asked before `asked_ms` compiles `file`. No edit window stops such a
/// build (KIT-D236): it may take its hold the moment the one before it lets go.
pub fn is_queued_ahead(file: &str, writer: &str, asked_ms: i64, at: HoldContext) -> io::Result<bool> {
    let path = at.resolved(file);
    let queue = queue_dir(&slot_dir(at.env));
    if !is_build_input(&path) || !std::path::Path::new(&queue).is_dir() {
        return Ok(false);
    }
    Ok(names_in(&queue)?.into_iter().any(|name| {
        read_rec(&jspath::join(Style::native(), &[&queue, &name])).is_some_and(|ticket| {
            // A build that stands aside for an edit (kit-build's `edits_first`) is not ahead of it.
            let stands_aside = js_value::truthy(ticket.get("yieldsToEdits"));
            !stands_aside && alive(Some(&ticket)) && is_other_writer(&ticket, writer) && stamp(ticket.get("ts")).is_some_and(|ts| ts < asked_ms) && compiles(&ticket, &path, at)
        })
    }))
}

/// The hold of another writer that compiles `file`.
pub fn build_hold_conflict(file: &str, writer: &str, holds: Option<&[Value]>, at: HoldContext) -> io::Result<Option<Value>> {
    Ok(compiling_holds(file, holds, at)?.into_iter().find(|h| is_other_writer(h, writer)))
}

pub fn hold_starter(hold: &Value) -> String {
    match truthy_text(hold.get("writer")) {
        Some(writer) => format!("writer {writer}"),
        None => truthy_text(hold.get("by")).unwrap_or_else(|| "unknown".to_string()),
    }
}

pub fn describe_hold(hold: &Value, now_ms: i64) -> String {
    if is_unreadable(hold) {
        return format!("a hold record still being written ({})", shown(hold.get("name")));
    }
    let age = stamp(hold.get("ts")).map_or_else(
        || "NaN".to_string(),
        |ts| ((now_ms - ts) as f64 / MS_PER_SECOND as f64 + 0.5).floor().max(0.0).to_string(),
    );
    let (pid, cwd, label) = (shown(hold.get("pid")), shown(hold.get("cwd")), shown(hold.get("label")));
    // The Node runner's label starts with the folder, the Rust runner's is the command alone.
    let command = label.strip_prefix(&format!("{cwd}: ")).unwrap_or(&label);
    format!("pid {pid}, {age}s, root {cwd}, {command}")
}

/// What stands where the command would when a name in it is one a shell would read. It repeats neither name.
const NO_COMMAND: &str = "No command is printed: the file name or writer id holds a character a shell would read. \
Wait for the file named above with the builds wait verb, quoting its name by hand.";

/// Whether double quotes hold `path` as written.
fn quotable_path(path: &str) -> bool {
    path.chars().all(|c| c.is_ascii_alphanumeric() || " /:._-()~".contains(c) || (!c.is_ascii() && c.is_alphabetic()))
}

/// Whether the writer filter of `shimmed_command` leaves `writer` as it is, read from the export it puts before a wait.
fn quotable_writer(writer: &str, at: HoldContext) -> bool {
    writer.is_empty()
        || shimmed_command("builds --wait x", "Bash", "", writer, at.cwd, at.env)
            .is_some_and(|command| command.contains(&format!("='{writer}';")))
}

/// The one-call wait for `file`, with the writer export the build-wrap gate wants, so a wait run verbatim passes it. A
/// name a shell would read gets words instead of a command.
pub fn build_wait_command(file: &str, writer: &str, at: HoldContext) -> String {
    let path = at.resolved(file).replace('\\', "/");
    if !quotable_path(&path) || !quotable_writer(writer, at) {
        return NO_COMMAND.to_string();
    }
    let who = if writer.is_empty() { String::new() } else { format!(" --writer \"{writer}\"") };
    let plain = format!("builds --wait \"{path}\"{who} --timeout {MAX_FOREGROUND_WAIT_S} --tool-timeout {HARNESS_FOREGROUND_S}");
    shimmed_command(&plain, "Bash", &shim_dir(at.kit_root), writer, at.cwd, at.env).filter(|c| !c.is_empty()).unwrap_or(plain)
}

fn clock(iso: &str) -> String {
    String::from_utf16_lossy(&iso.encode_utf16().skip(11).take(8).collect::<Vec<_>>())
}

fn last_window(file: &str, at: HoldContext) -> Option<Value> {
    window::window_for(file, at.now_ms, at.place()).ok().flatten()
}

/// What happened since `builds --wait` last returned free for the file: a new build, or the same one compiling again.
pub fn after_wait_lines(window: Option<&Value>, hold: &Value) -> Vec<String> {
    let Some(window) = window.filter(|w| w.get("kind").and_then(Value::as_str) == Some(kind::FREE)) else { return Vec::new() };
    let freed = clock(&shown(window.get("ts")));
    let is_new = matches!((stamp(hold.get("ts")), stamp(window.get("ts"))), (Some(h), Some(w)) if h > w);
    vec![if is_new {
        format!("  note: this build is NEW: it started at {}Z, after builds --wait returned free at {freed}Z", clock(&shown(hold.get("ts"))))
    } else {
        format!("  note: this build was already running when builds --wait returned free at {freed}Z; it began compiling again (the next target) since")
    }]
}

/// The refusal of an edit whose batch already had an edit of this crate refused while no build holds it any more.
/// `earlier` is that refusal's record, `{ file, ts }`.
pub fn batch_refusal_message(file: &str, earlier: &Value, footer: &str) -> String {
    let earlier_file = shown(earlier.get("file"));
    [
        format!(
            "BLOCKED: an earlier edit of this batch to this crate ({earlier_file}) was refused at {}Z because another writer's cargo build was compiling it (KIT-T1281); {file} is refused too.",
            clock(&shown(earlier.get("ts")))
        ),
        "A batch of edits lands whole or not at all: letting the rest through would leave the crate half edited (a method refused, its users written)".to_string(),
        "for every other writer. Send that edit again first, word for word: it waits for the build by itself and starts the batch over. A changed".to_string(),
        format!("version of it is refused like the rest: send that, and the rest, once it has landed. This refusal lapses {BATCH_REFUSAL_S} s after that edit was refused."),
        String::new(),
        footer.to_string(),
    ]
    .join("\n")
}

/// The refusal of an edit whose wait ended while `hold` still compiles the file, in three lines. `half_edited` is what the
/// writer leaves broken, said on the last one.
pub fn still_held_message(file: &str, hold: &Value, waited_s: u64, half_edited: &[String], at: HoldContext) -> String {
    let warnings: String = half_edited.iter().filter(|line| line.contains("HALF EDITED")).map(|line| format!(" {}", line.trim())).collect();
    let build = describe_hold(hold, at.now_ms).replace(['\r', '\n'], " ");
    format!(
        "BLOCKED: another writer's cargo build still compiles {file} after a {waited_s} s wait (check-id checkout-holder).\n  build: {build}\n  Send the edit again word for word. For {BATCH_REFUSAL_S} s a changed version is refused, as any other edit of the same crate is: send that once this one has landed.{warnings}"
    )
}

/// Records the refused or waiting edit as a pending-edit window and keeps its place for a resend; the refusal stands
/// without either. When the edit was first asked, which is `at.now_ms` when no window can be written.
pub fn note_refused_edit(file: &str, writer: &str, at: HoldContext) -> i64 {
    let Ok(opened) = window::open_window(file, writer, window::REFUSED_WINDOW_S, kind::REFUSED, at.now_ms, at.place()) else { return at.now_ms };
    let Some(begun) = opened.get("begun").and_then(Value::as_f64) else { return at.now_ms };
    let _ = edit_place::keep(file, writer, begun, at.now_ms, at.place());
    begun as i64
}

/// Marks the edit as let through, for a build whose hold comes after the guard's look at the holds: the caller looks once
/// more after this. A file no build reads gets no mark. It counts from now: the event may have begun long before.
pub fn mark_admitted(file: &str, writer: &str, at: HoldContext) -> io::Result<()> {
    if !is_build_input(&at.resolved(file)) {
        return Ok(());
    }
    admitted_edit::mark(file, writer, Clock::system().now_ms, at.place())
}

/// Whether an edit of a build's source landed with no mark left, so that a build may have started before it. Asked before
/// `note_edit_landed`, which takes the mark away.
pub fn landed_unmarked(file: &str, writer: &str, at: HoldContext) -> bool {
    is_build_input(&at.resolved(file)) && !admitted_edit::is_marked(file, writer, Clock::system().now_ms, at.place())
}

/// Whether `writer`'s edit of `file` was let through and has not landed; only a file a build reads is marked.
pub fn is_writing(file: &str, writer: &str, at: HoldContext) -> bool {
    admitted_edit::is_marked(file, writer, Clock::system().now_ms, at.place())
}

/// The edit is not on its way to landing.
pub fn unmark_admitted(file: &str, writer: &str, at: HoldContext) {
    admitted_edit::unmark(file, writer, at.place());
}

/// The writer's edit of `file` landed or failed: its mark goes, and its windows shrink to the gap before the next edit of the
/// batch.
pub fn note_edit_landed(file: &str, writer: &str, at: HoldContext) -> io::Result<()> {
    unmark_admitted(file, writer, at);
    window::settle_windows(file, writer, window::EDIT_GAP_S, at.now_ms, at.place())
}

/// The writer's edit of `file` passed the guard and is on its way to landing: its window stays open meanwhile.
pub fn note_edit_in_flight(file: &str, writer: &str, at: HoldContext) -> io::Result<()> {
    window::hold_windows_in_flight(file, writer, window::IN_FLIGHT_S, at.now_ms, at.place())
}

pub fn hold_scope_lines(abs_file: &str, hold: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    let chain = scope_via(abs_file, hold.get("scopeVia"));
    if !chain.is_empty() {
        lines.push(format!("  why this file: it is reached through {chain}"));
    }
    let crates = held_crates(hold.get("scopeVia"));
    if !crates.is_empty() {
        lines.push(format!("  crates that build compiles: {}. Send no edit into any of them before a wait says free: a batch would land partly.", crates.join(", ")));
    }
    if let Some(reason) = truthy_text(hold.get("scopeReason")) {
        lines.push(format!("  scope: wider than the build's dependency closure because {reason}"));
    }
    lines
}

/// What the block message names.
pub struct Refusal<'a> {
    pub file: &'a str,
    /// Empty stands for `file`.
    pub abs_file: &'a str,
    pub hold: &'a Value,
    pub footer: &'a str,
    pub writer: &'a str,
    /// Lines that follow the hold, for a crate the refused edit leaves half edited.
    pub extra: &'a [String],
}

pub fn build_hold_message(refusal: &Refusal, at: HoldContext) -> String {
    let Refusal { file, abs_file, hold, footer, writer, extra } = *refusal;
    let abs_file = if abs_file.is_empty() { file } else { abs_file };
    let mut lines = vec![
        format!("BLOCKED: a cargo build is compiling {file}'s crate and another writer started it (KIT-T1114)."),
        format!("  build: {}", describe_hold(hold, at.now_ms)),
        format!("  started by: {}", hold_starter(hold)),
    ];
    lines.extend(hold_scope_lines(abs_file, hold));
    lines.extend(after_wait_lines(last_window(abs_file, at).as_ref(), hold));
    lines.extend_from_slice(extra);
    lines.extend([
        String::new(),
        "A test or build run sent in the same message as this edit measured the old tree: its result is stale, never a finding.".to_string(),
        "Rerun it in a message of its own after the edit lands (KIT-T1662).".to_string(),
        "Edits of this batch that already landed stand: this refused edit may be the one that completes them, so retry it first.".to_string(),
        "A write now lands in the sources that build reads; this edit is refused, not queued. Edits outside what the build".to_string(),
        "compiles, and your own builds, are never held. Wait once, in ONE foreground call, then retry the edit:".to_string(),
        format!("  {}", build_wait_command(abs_file, writer, at)),
        format!(
            "(Bash timeout {}. It returns the moment no build compiles the file, or after {MAX_FOREGROUND_WAIT_S} s with exit 2,",
            HARNESS_FOREGROUND_S * MS_PER_SECOND
        ),
        format!(
            "naming the holder and how long it held. After it returns free, no other writer's build that asks from then on starts on the file for {} s or until your edit lands; one that asked before this refusal may start: retry the edit at once.",
            window::FREE_WINDOW_S
        ),
        "Past the cap, write your handoff or do work that touches no file of that crate.)".to_string(),
        String::new(),
        footer.to_string(),
    ]);
    lines.join("\n")
}
