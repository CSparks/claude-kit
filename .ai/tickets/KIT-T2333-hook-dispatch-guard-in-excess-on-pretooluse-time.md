---
id: KIT-T2333
title: hook dispatch-guard in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T20:37:06Z
updated: 2026-12-25T20:37:06Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, Agent.
Every hook's times: hook-service --times

dispatch-guard: 5 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-25T20:35:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, Agent. Slowest: 2336 ms at 2026-12-25T20:35:03.830Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, Agent); 1023 ms at 2026-12-25T20:35:11.566Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, Agent); 506 ms at 2026-12-25T20:35:26.596Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, Agent).

kit-bug-shape: hook-excess:time:dispatch-guard
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
**Why dispatch-guard and landed-notice ran over budget (2026-12-27).**

Six agents were launched and answered in one message from session 96ca10c2, whose transcript was 55.0 MB.

1. dispatch-guard builds the footer of its refusals up front, about 19 places in refusals.rs, also when nothing is refused. Each footer read and searched the whole transcript (`block_triage::rule_shown`). One read and search: 55.0 MB median 31.0 ms (min 21.4) at 82 % CPU; 21.4 MB median 12.8 ms (min 9.0) at 94 % CPU. Recorded runs: 7 in the 55 MB session, median 1265 ms, 860 to 2978; 24 in the 21 MB session, median 248 ms, 156 to 1150. 0 programs started. 19 reads explain about 590 ms of the 1265 ms at this load; the rest is NOT measured (load and simultaneous launches are the likely part).
2. landed-notice and receipt-note share one incremental transcript reader. It dropped its kept copy before it parsed, so calls arriving together each parsed the file from the start. Five results within 22 ms at 16:49:00Z: landed-notice 840 to 1320 ms, receipt-note 943 to 1899 ms; the next call 5.6 ms. 12.59 MB had been added since the prompt. A whole parse in Node of the same file: 343 ms.
3. The same five events started two git programs each, although neither checkout had a commit since 12-25: the landed-commit reader asked git before looking at the local commit record, which already said none.

All timings are under load (7 to 16 cargo or rustc processes), so they locate the cost and are no benchmark.

Fix: whether the full rule was shown is kept in the transcript digest, so a footer costs a check of the appended lines; one call at a time reads a given file and the ones waiting take only what is new; a turn that committed nothing starts no git. No budget raised, no notice changed. The first read of a transcript after the service starts still parses it whole.

STATE: written against ae1c7b68, `git apply --check` passes, rustfmt parses it. Rust NOT compiled and NOT tested: no Rust build was allowed. Not in the tree.
Tests to run: `cargo test -p kit-store --test transcript_reader`, `-p hook-dispatch-guard --test budget`, `-p hook-dispatch-guard --test parity`, `-p hook-reply-rules --test git`, `-p hook-landed-notice --test parity`, `-p hook-receipt-note --test port`.

```diff
diff -ruN a/rust/crates/hook-dispatch-guard/tests/budget.rs b/rust/crates/hook-dispatch-guard/tests/budget.rs
--- a/rust/crates/hook-dispatch-guard/tests/budget.rs	2026-12-27 10:57:01.245495800 -0600
+++ b/rust/crates/hook-dispatch-guard/tests/budget.rs	2026-12-27 11:01:29.476549900 -0600
@@ -29,6 +29,23 @@
     }
 }
 
+/// Every check builds its refusal's footer, which asks what the transcript showed: a long session must not pay per check.
+#[test]
+fn a_launch_in_a_long_session_does_not_read_the_transcript_again() {
+    const TRANSCRIPT_BYTES: usize = 50_000_000;
+    let sides = world::pair(&|_| {});
+    let side = &sides[1];
+    let row = format!("{}\n", json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "word ".repeat(2_000) }] } }));
+    side.write("t.jsonl", &row.repeat(TRANSCRIPT_BYTES / row.len()));
+    let prompt = format!("[job: build] {TAGS} [paths: src/laps.rs] fix KIT-T9002, the lap counter. Leave it compiling.");
+    let input = json!({ "subagent_type": "claude-kit:implementer", "description": "[Sonnet 5.6] laps", "model": "sonnet", "prompt": prompt });
+    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "budget", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir), "tool_input": input });
+    let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(world::now_ms()), |call, (name, value)| call.env(name, value));
+    // The first ask in the life of the service parses the file.
+    let _ = Check::run(CHECK, &call().build());
+    call().assert_within(CHECK, Budget::ORDINARY).expect("no fault");
+}
+
 #[test]
 fn an_ordinary_launch_starts_no_program() {
     let sides = world::pair(&|_| {});
diff -ruN a/rust/crates/hook-reply-rules/src/landed_commits.rs b/rust/crates/hook-reply-rules/src/landed_commits.rs
--- a/rust/crates/hook-reply-rules/src/landed_commits.rs	2026-12-27 10:56:00.918669400 -0600
+++ b/rust/crates/hook-reply-rules/src/landed_commits.rs	2026-12-27 11:01:29.476549900 -0600
@@ -164,6 +164,9 @@
 fn find_landed(root: &str, window: &Window, env: &Env) -> Option<Vec<Commit>> {
     // Without a reflog, "made here" cannot be told from "pulled in", and the filter stays off.
     let own = window.own_only.then(|| made_since(root, window.since_ms - window.skew_ms)).flatten();
+    if own.as_ref().is_some_and(HashMap::is_empty) {
+        return Some(Vec::new());
+    }
     let mut landed = try_commits_since(root, window, env)?;
     landed.retain(|commit| own.as_ref().is_none_or(|own| own.contains_key(&commit.sha)) && commit.is_real_work());
     Some(landed)
diff -ruN a/rust/crates/hook-reply-rules/tests/git.rs b/rust/crates/hook-reply-rules/tests/git.rs
--- a/rust/crates/hook-reply-rules/tests/git.rs	2026-12-27 10:56:00.950838700 -0600
+++ b/rust/crates/hook-reply-rules/tests/git.rs	2026-12-27 11:01:29.478056400 -0600
@@ -107,6 +107,17 @@
 }
 
 #[test]
+fn a_turn_that_committed_nothing_starts_no_git() {
+    let temp = Temp::new();
+    let process = Env::from_process();
+    let root = repository(&process, &temp);
+    let env = process.for_event();
+    let later = kit_base::Clock::system().now_ms + 3_600_000;
+    assert!(landed::landed_this_turn(&root, later, &env).is_empty());
+    assert_eq!(env.starts() + env.shared_starts(), 0);
+}
+
+#[test]
 fn a_git_read_that_fails_claims_nothing_pushed() {
     let temp = Temp::new();
     let env = Env::from_process();
diff -ruN a/rust/crates/kit-store/src/block_triage.rs b/rust/crates/kit-store/src/block_triage.rs
--- a/rust/crates/kit-store/src/block_triage.rs	2026-12-27 10:54:23.493317700 -0600
+++ b/rust/crates/kit-store/src/block_triage.rs	2026-12-27 11:01:29.474034200 -0600
@@ -1,28 +1,20 @@
 //! The block-triage rule every gate block carries (hooks/lib/block-triage.mjs): in full until the session transcript
 //! shows it reached the agent once, then in one line. The caller names the transcript; empty means unknown.
 
+use crate::transcript;
+
 pub const TRIAGE_ANSWERS: [&str; 4] = ["PROCESS FAILURE", "KIT BUG", "KNOWN KIT BUG, FIX IN PROGRESS", "GATE TOO STRICT"];
 
-const FULL_RULE_MARK: &str = "ticket the root cause and a prevention that stops the recurrence";
+pub(crate) const FULL_RULE_MARK: &str = "ticket the root cause and a prevention that stops the recurrence";
 
 pub const TRIAGE_LINE: &str = "BLOCK TRIAGE (KIT-D154): in your next reply that carries no questionnaire say which of four this is (never above a questionnaire or its resend: that message holds only the decision, KIT-D204). PROCESS FAILURE (you broke a rule the gate enforces): ticket the root cause and a prevention that stops the recurrence, filed in the claude-kit store by default (KIT-D191: process failures are kit-level, never the session's project). A refusal that already stopped the act (a shell read or tree search refused before it ran) is still your process failure: find its root cause and build a prevention for future agents this turn (KIT-D194); join the open ticket for the same shape, or file one, and dispatch (a subagent reports it to its coordinator); a failure that reached the maintainer still gets a ticket and a fix agent. KIT BUG (the gate misfired, missed or printed too little): ticket it and dispatch the fix agent this turn (KIT-D145). KNOWN KIT BUG, FIX IN PROGRESS: name the open ticket id and the agent working it; no new ticket, no new dispatch. GATE TOO STRICT (the block stopped reasonable work): satisfy it as written, run `gate-strictness mark <check-id> stopped \"<what reasonable work it stopped>\"` so repeat offenders surface as loosen candidates (KIT-D190); never add an exclusion or route around it, and loosening goes to the maintainer first.";
 
 pub const TRIAGE_SHORT: &str = "BLOCK TRIAGE (KIT-D154): say first in your next reply with no questionnaire (KIT-D204) whether this is a PROCESS FAILURE (file it in the kit store), a KIT BUG, a KNOWN KIT BUG, FIX IN PROGRESS, or a GATE TOO STRICT (record it: `gate-strictness mark <check-id> stopped \"<what reasonable work it stopped>\"`; the full rule came with this session's first block). A refusal that already stopped an act that was your process failure still gets a prevention this turn: the open ticket for that shape or a new one, and a dispatch (a subagent tells its coordinator).";
 
-/// Is a line a user-role entry: a tool result or a hook's Stop feedback the agent was shown.
-fn shown_entry(line: &str) -> bool {
-    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v.get("type").and_then(|t| t.as_str()) == Some("user"))
-}
-
-fn rule_shown(transcript: &str) -> bool {
-    if transcript.is_empty() {
-        return false;
-    }
-    let Ok(bytes) = std::fs::read(transcript) else {
-        return false;
-    };
-    let text = String::from_utf8_lossy(&bytes);
-    text.contains(FULL_RULE_MARK) && text.split('\n').any(|line| line.contains(FULL_RULE_MARK) && shown_entry(line))
+/// A user-role entry, a tool result or a hook's Stop feedback, held the full rule. Only the lines added since the last ask
+/// are read, so a check may build its footer whether or not it refuses.
+fn rule_shown(path: &str) -> bool {
+    !path.is_empty() && transcript::read(path).is_ok_and(|reading| reading.digest.triage_rule_shown)
 }
 
 pub fn triage_text(transcript: &str) -> &'static str {
diff -ruN a/rust/crates/kit-store/src/transcript/digest.rs b/rust/crates/kit-store/src/transcript/digest.rs
--- a/rust/crates/kit-store/src/transcript/digest.rs	2026-12-27 10:57:01.142741700 -0600
+++ b/rust/crates/kit-store/src/transcript/digest.rs	2026-12-27 11:01:29.474034200 -0600
@@ -10,6 +10,7 @@
 use regex::Regex;
 use serde_json::{Map, Value};
 
+use crate::block_triage::FULL_RULE_MARK;
 use crate::dispatch::harness_frames::from_elsewhere;
 use crate::dispatch::turn_text::{harness_text, is_system_notice};
 use crate::frameworks::assistant_text::{assistant_blocks_of, assistant_text_of, Block};
@@ -81,6 +82,8 @@
     pub earlier_reply: Option<String>,
     /// The maintainer's newest message, mid-turn ones included, and whether a turn has ended since it.
     pub latest: Option<(String, bool)>,
+    /// A user entry held the full block-triage rule.
+    pub triage_rule_shown: bool,
     /// Each token once, in the order first said.
     shas_before_last: Vec<String>,
     shas_kept: HashSet<String>,
@@ -211,6 +214,7 @@
         let Ok(value) = jsjson::parse(&String::from_utf8_lossy(line)) else {
             return;
         };
+        self.triage_rule_shown = self.triage_rule_shown || (is_type(&value, "user") && String::from_utf8_lossy(line).contains(FULL_RULE_MARK));
         self.session_facts(&value);
         self.typed_message(&value);
         let Some(entry) = entry_of(&value, trim) else {
diff -ruN a/rust/crates/kit-store/src/transcript/reader.rs b/rust/crates/kit-store/src/transcript/reader.rs
--- a/rust/crates/kit-store/src/transcript/reader.rs	2026-12-27 10:54:23.514142500 -0600
+++ b/rust/crates/kit-store/src/transcript/reader.rs	2026-12-27 11:01:29.475540000 -0600
@@ -1,6 +1,6 @@
 //! The incremental read. A digest is kept with the file's creation time, the offset read to and the bytes just before
-//! it; only what was appended since is parsed, and a file that shrank or was replaced is read from the start. No lock is
-//! held while a file is read, so sessions never wait on each other; the checks of one event share one read.
+//! it; only what was appended since is parsed, and a file that shrank or was replaced is read from the start. One call at a
+//! time reads a file: those that arrive meanwhile wait and take in only what it left. Other files are not waited for.
 
 use std::collections::HashMap;
 use std::fs::File;
@@ -40,6 +40,18 @@
     KEPT.lock().unwrap_or_else(PoisonError::into_inner)
 }
 
+/// The turn each file's readers take.
+static READERS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
+
+fn turn_at(path: &str) -> Arc<Mutex<()>> {
+    let mut readers = READERS.lock().unwrap_or_else(PoisonError::into_inner);
+    if readers.len() >= MOST_TRANSCRIPTS {
+        // A turn someone holds or waits for has a second owner.
+        readers.retain(|_, turn| Arc::strong_count(turn) > 1);
+    }
+    Arc::clone(readers.entry(path.to_string()).or_default())
+}
+
 pub struct Reading {
     pub digest: Arc<Digest>,
     /// Bytes this call read, the check of the old part apart.
@@ -60,6 +72,8 @@
 /// What the file holds now. An unterminated last line that reads as JSON is in the answer and is read again next time,
 /// a half line with it: the offset stops after the last newline.
 pub fn read(path: &str) -> io::Result<Reading> {
+    let turn = turn_at(path);
+    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
     let mut file = File::open(path)?;
     let meta = file.metadata()?;
     let created = meta.created().ok();
@@ -108,12 +122,8 @@
     Ok(Reading { digest, bytes_read: whole + tail as u64 })
 }
 
-/// Another reader may have gone further meanwhile; the longer read stays.
 fn keep(path: &str, at: Position, digest: Arc<Digest>) {
     let mut kept = kept();
-    if kept.get(path).is_some_and(|k| k.at.created == at.created && k.at.offset > at.offset) {
-        return;
-    }
     let now = Instant::now();
     kept.retain(|_, k| now.duration_since(k.asked).as_millis() < u128::from(IDLE_MS));
     while kept.len() >= MOST_TRANSCRIPTS && !kept.contains_key(path) {
diff -ruN a/rust/crates/kit-store/tests/transcript_reader.rs b/rust/crates/kit-store/tests/transcript_reader.rs
--- a/rust/crates/kit-store/tests/transcript_reader.rs	2026-12-27 10:54:23.566490800 -0600
+++ b/rust/crates/kit-store/tests/transcript_reader.rs	2026-12-27 11:01:29.475540000 -0600
@@ -1,8 +1,10 @@
 use std::fs::OpenOptions;
 use std::io::Write;
 use std::path::PathBuf;
+use std::sync::Barrier;
 use std::time::Instant;
 
+use kit_store::block_triage::{triage_text, TRIAGE_LINE, TRIAGE_SHORT};
 use kit_store::dispatch::turn_text::{calls_of, turn_of};
 use kit_store::transcript::{read, FIRST_READ_BUDGET_MS};
 use serde_json::{json, Value};
@@ -103,6 +105,43 @@
     assert!(again.digest.named_ids.is_empty());
 }
 
+/// Several agent results arrive at once, each after the transcript grew.
+#[test]
+fn calls_at_the_same_moment_read_the_file_once() {
+    const CALLS: usize = 8;
+    let path = file("together");
+    let name = path.to_string_lossy().into_owned();
+    let row = lines(&[assistant(json!([{ "type": "text", "text": "word ".repeat(200) }]))]);
+    append(&path, row.repeat(2_000).as_bytes());
+    read(&name).expect("read");
+    append(&path, row.as_bytes());
+    let start = Barrier::new(CALLS);
+    let one = || {
+        start.wait();
+        read(&name).expect("read").bytes_read
+    };
+    let bytes: u64 = std::thread::scope(|scope| {
+        let calls: Vec<_> = (0..CALLS).map(|_| scope.spawn(one)).collect();
+        calls.into_iter().map(|call| call.join().expect("a reader")).sum()
+    });
+    assert_eq!(bytes, row.len() as u64);
+    let _ = std::fs::remove_file(path);
+}
+
+#[test]
+fn the_triage_rule_is_short_once_a_user_entry_held_it() {
+    let path = file("triage");
+    let name = path.to_string_lossy().into_owned();
+    assert_eq!(triage_text(&name), TRIAGE_LINE, "no transcript");
+    append(&path, lines(&[assistant(json!([{ "type": "text", "text": TRIAGE_LINE }]))]).as_bytes());
+    assert_eq!(triage_text(&name), TRIAGE_LINE, "the agent quoting it is not the rule being shown");
+    append(&path, lines(&[user("2026-01-02T03:00:00.000Z", TRIAGE_LINE)]).as_bytes());
+    assert_eq!(triage_text(&name), TRIAGE_SHORT);
+    append(&path, lines(&[user("2026-01-02T04:00:00.000Z", "a new prompt")]).as_bytes());
+    assert_eq!(triage_text(&name), TRIAGE_SHORT, "a later prompt does not forget it");
+    let _ = std::fs::remove_file(path);
+}
+
 #[test]
 fn a_long_transcript_is_first_read_within_its_budget() {
     let path = file("long");
```

Landed in ab7350a2 (one shared reading of a session transcript) and live since 18:07Z. Five agent results within 22 ms cost receipt-note 943 to 1899 ms and landed-notice 840 to 1320 ms before; since then receipt-note takes 0.01 to 0.11 ms and landed-notice 4.7 and 6.2 ms on a sent message (few samples, builds running). dispatch-guard had a median of 1265 ms on a 55 MB session before; no launch was seen since the publish, so its live gain is not measured, only its budget test.
Still open: landed-notice at a typed prompt of a session whose agents wrote in framework checkouts took 2277, 2624 and 2725 ms (allowance 2000 ms, builds running). The likely part is its look for work no live agent owns, which asks git in those checkouts; not proven step by step. framework-drift-stop at a stop: 3294, 2320 and 15864 ms with 4 to 5 programs, against a median of 6011 ms with 16 to 34 programs; in the 15.9 s one flush took 15.5 s in the same event, cause not found.
### comment #1 [2026-12-27 20:53] @claude
times.jsonl since 18:07Z, after ab7350a2 went live (under build load): 10 dispatch-guard runs, all over 100 ms (budget 50): passing 105-273 ms, refused 146-147 ms, warned 1711 and 1758 ms (20:27Z). So the footer fix did not bring it inside budget; the rest is not profiled yet.
### comment #2 [2026-12-27 21:03] @claude
Profiled (release, real project, under build load). dispatch-guard warm launch ~100 ms against 50: shared-tree check 47-55 ms and handoff check 25-32 ms. successor-gate warm: live roster rows 64-120 ms, handback reconcile 80-87 ms. Cause shared by all four: Definitions::frontmatter (kit-store/src/tickets/model_tag.rs) re-read the agent definition file for every roster row asked about. Fix in the tree: read once an event; test kit-store/tests/definition_once.rs (run-20261227210016-vfwu, not finished when written). Still to do: commit, publish, measure again. The live-roster walk of every session's agent transcripts (95 sessions, 2124 files, 29 ms in node) remains. flush was not re-profiled here; its last probe is on KIT-T2374.
### comment #3 [2026-12-27 21:19] @claude
Correction to the note above: that the definition re-read is the cause of the roster-row costs in dispatch-guard and successor-gate is read from code, not measured by a split. Committed a98f6842 (test definition_once passed). No live timing run since publish yet.

a928e9a2 (published). Causes: (1) plan and design briefs re-read and re-weighed every decision of the project and framework stores on each start (67-84 ms), also the cost of design-rulings-notice; (2) the handoff check measured every roster transcript before knowing a row owed a handoff; (3) the unsaved-work lookup started two gits per stash (35 starts, 3.9-5.1 s in the d1cc84dd rows). Probe on the last five real marblequest briefs, warm: plan briefs 115-130 ms before (CPU 82-93) and 36-42 ms after (CPU 91); build briefs 84-95 before and 45-57 after. Under load a build brief can still pass 50 ms: what is left is the roster read and transcript checks (about 20 ms), the handoff read (about 10) and the waste warning (about 12). Times-holding test: hook-dispatch-guard budget (2400 decisions: 75.6 ms without the fix, passes with it).

Live on a928e9a2, 2026-12-29 01:39Z to about 01:47Z: no agent start yet, so no dispatch-guard row to read. Stays open.

No agent start was timed between the a928e9a2 publish and 2026-12-29 02:38Z, so no live reading yet. Stays open.

## History
- [2026-12-25 20:37] (created) bug — hook dispatch-guard in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-27 16:48] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, main thread, Agent. Every hook's times: hook-service --times di
- [2026-12-27 20:48] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, Agent. Every hook's times: hook-service --times di
- [2026-12-27 20:53] (comment) @claude: times.jsonl since 18:07Z, after ab7350a2 went live (under build load): 10 dispatch-guard runs, all over 100 ms (budget 5 (full comment #1 in ## Notes)
- [2026-12-27 21:03] (comment) @claude: Profiled (release, real project, under build load). dispatch-guard warm launch ~100 ms against 50: shared-tree check 47- (full comment #2 in ## Notes)
- [2026-12-27 21:13] (landed) a98f6842 An event reads each agent definition once however many roster rows ask (implements KIT-T2333)
- [2026-12-27 21:19] (comment) @claude: Correction to the note above: that the definition re-read is the cause of the roster-row costs in dispatch-guard and suc (full comment #3 in ## Notes)
- [2026-12-29 01:05] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, Agent. Every hook's times: hook-service --times di
- [2026-12-29 01:38] (landed) a928e9a2 Keep the decision list between events so agent starts stop re-reading it (implements KIT-T2333, KIT-T2386)
