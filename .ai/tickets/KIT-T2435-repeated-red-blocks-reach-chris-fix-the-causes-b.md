---
id: KIT-T2435
title: Repeated red blocks reach Chris: fix the causes by frequency, in the preamble or the checks
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T16:33:56Z
updated: 2026-12-27T16:33:56Z
---

## Description
Chris, 2026-12-27: 'everytime I see a block of red from Claude Kit and it doesn't get addressed, it pisses me off. Either fix it in the preamble to a session or fix it in th ekit... not because I want it muted. I want the underlying problem fixed.' Evidence, gate-strictness report 2026-12-27 (blocks / marked as stopping reasonable work): checkout-holder 547/18, source-shell-write 451/137, crate-check 249/4, build-wrap 162/4, framework-drift-stop 113/32, source-discovery 113/14, hook-entry-run 57/17. This session (marblequest 96ca10c2, 2026-12-27): land-alert demanded the same 7 old commits of another session again after several replies had given [no-alert: reason], because the waiver is not remembered; red-test-dispatch fired on a test already repaired in the same turn; one-file-search refused shell reads of saved logs 3 times although the preamble names them.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
BLOCK COUNT, last 14 days, from the gate-strictness record (2026-12-13 to 2026-12-27; the hooks became the Rust service about 2026-12-25 06:00Z, so the last two columns are what still happens).

| Check | Blocks | Main | Subagent | Marked wrong (raw) | Marked wrong (each once) | Not marked wrong | Since 12-25 06:00Z main / subagent | Marked wrong since |
|---|---|---|---|---|---|---|---|---|
| checkout-holder | 530 | 41 | 489 | 18 | 14 | 516 | 0 / 348 | 4 |
| source-shell-write | 451 | 269 | 182 | 137 | 103 | 348 | 5 / 26 | 3 |
| one-file-search | 347 | 245 | 102 | 3 | 3 | 344 | 15 / 48 | 0 |
| crate-check | 191 | 55 | 136 | 4 | 4 | 187 | 2 / 33 | 2 |
| store-shell-write | 171 | 132 | 39 | 2 | 2 | 169 | 0 / 1 | 0 |
| build-wrap | 157 | 103 | 54 | 4 | 4 | 153 | 3 / 23 | 0 |
| crate-folder | 135 | 1 | 134 | 0 | 0 | 135 | 0 / 0 | 0 |
| framework-drift-stop | 113 | 113 | 0 | 32 | 32 | 81 | 58 / 0 | 12 |
| source-discovery | 104 | 78 | 26 | 14 | 12 | 92 | 9 / 16 | 5 |
| hook-entry-run | 57 | 14 | 43 | 17 | 17 | 40 | 0 / 0 | 0 |
| magic-numbers | 48 | 39 | 9 | 3 | 3 | 45 | 0 / 2 | 0 |
| blocks-hit | 47 | 44 | 3 | 0 | 0 | 47 | 0 / 0 | 0 |
| wait-poll | 45 | 9 | 36 | 2 | 2 | 43 | 1 / 35 | 0 |
| commit-foreign | 44 | 22 | 22 | 15 | 12 | 32 | 1 / 16 | 4 |
| closing-reply | 27 | 27 | 0 | 4 | 4 | 23 | 3 / 0 | 0 |
| file-length | 27 | 19 | 8 | 1 | 1 | 26 | 8 / 2 | 0 |
| land-alert | 23 | 23 | 0 | 6 | 6 | 17 | 7 / 0 | 1 |
| push-drift | 23 | 15 | 8 | 13 | 6 | 17 | 4 / 8 | 5 |
| crate-test-coverage | 20 | 4 | 16 | 1 | 1 | 19 | 1 / 9 | 0 |
| idle-stop | 18 | 18 | 0 | 7 | 7 | 11 | 3 / 0 | 3 |
| prose-ask | 17 | 17 | 0 | 2 | 2 | 15 | 6 / 0 | 1 |
| dispatch-difficulty | 17 | 17 | 0 | 0 | 0 | 17 | 7 / 0 | 0 |
| flush | 17 | 17 | 0 | 0 | 0 | 17 | 1 / 0 | 0 |
| store-write | 16 | 4 | 12 | 0 | 0 | 16 | 0 / 2 | 0 |
| store-grep | 15 | 10 | 5 | 1 | 1 | 14 | 0 / 1 | 0 |
| commit-log | 10 | 9 | 1 | 7 | 4 | 6 | 0 / 1 | 0 |
| broker-wait | 10 | 2 | 8 | 3 | 3 | 7 | 0 / 5 | 1 |
| question-grounded | 9 | 9 | 0 | 2 | 2 | 7 | 0 / 0 | 0 |
| comment-narration | 9 | 2 | 7 | 2 | 2 | 7 | 0 / 2 | 0 |
| comment-length | 9 | 6 | 3 | 3 | 3 | 6 | 0 / 0 | 0 |
| asked-answer | 8 | 8 | 0 | 0 | 0 | 8 | 0 / 0 | 0 |
| question-summary-kept | 8 | 8 | 0 | 0 | 0 | 8 | 2 / 0 | 0 |
| python-stdin | 7 | 3 | 4 | 0 | 0 | 7 | 0 / 2 | 0 |
| upstream-policy | 7 | 6 | 1 | 2 | 2 | 5 | 0 / 1 | 0 |
| red-test-dispatch | 6 | 6 | 0 | 2 | 2 | 4 | 3 / 0 | 2 |
| tests-not-implicit | 6 | 6 | 0 | 1 | 1 | 5 | 1 / 0 | 0 |
| uat-day | 6 | 6 | 0 | 0 | 0 | 6 | 3 / 0 | 0 |
| unread-overwrite | 6 | 0 | 6 | 0 | 0 | 6 | 0 / 6 | 0 |
| open-fault-dispatch | 5 | 5 | 0 | 1 | 1 | 4 | 2 / 0 | 0 |
| seeds-for-critique | 4 | 4 | 0 | 5 | 5 | 0 | 4 / 0 | 4 |
| pin-sha | 4 | 3 | 1 | 1 | 1 | 3 | 1 / 1 | 0 |
| pre-push-wired | 4 | 2 | 2 | 0 | 0 | 4 | 0 / 0 | 0 |
| ui-pixel-literal | 4 | 3 | 1 | 1 | 1 | 3 | 1 / 1 | 0 |
| destructive-command | 4 | 0 | 4 | 0 | 0 | 4 | 0 / 4 | 0 |
| framework-checked | 3 | 3 | 0 | 0 | 0 | 3 | 0 / 0 | 0 |
| claims-release | 3 | 1 | 2 | 0 | 0 | 3 | 0 / 0 | 0 |
| dispatch-job | 3 | 3 | 0 | 0 | 0 | 3 | 0 / 0 | 0 |
| brief-grounded | 3 | 3 | 0 | 1 | 1 | 2 | 1 / 0 | 1 |
| shared-tree-dispatch | 3 | 3 | 0 | 0 | 0 | 3 | 2 / 0 | 0 |
| request-capture | 3 | 3 | 0 | 0 | 0 | 3 | 1 / 0 | 0 |
| process-failure-dispatch | 2 | 2 | 0 | 0 | 0 | 2 | 1 / 0 | 0 |
| question-standalone | 2 | 2 | 0 | 1 | 1 | 1 | 0 / 0 | 0 |
| readonly-orders | 2 | 2 | 0 | 0 | 0 | 2 | 1 / 0 | 0 |
| branch-guard | 2 | 2 | 0 | 0 | 0 | 2 | 0 / 0 | 0 |
| sync-data | 2 | 2 | 0 | 0 | 0 | 2 | 1 / 0 | 0 |
| registry-guard | 2 | 2 | 0 | 1 | 1 | 1 | 0 / 0 | 0 |
| test-exe-in-place | 2 | 2 | 0 | 0 | 0 | 2 | 0 / 0 | 0 |
| commit-message-file | 2 | 2 | 0 | 0 | 0 | 2 | 1 / 0 | 0 |
| brief-decisions | 2 | 2 | 0 | 1 | 1 | 1 | 0 / 0 | 0 |
| commit-gate | 2 | 0 | 2 | 0 | 0 | 2 | 0 / 2 | 0 |
| question-ready | 1 | 1 | 0 | 0 | 0 | 1 | 0 / 0 | 0 |
| orphan-shells | 1 | 1 | 0 | 0 | 0 | 1 | 0 / 0 | 0 |
| pin-restore | 1 | 1 | 0 | 1 | 1 | 0 | 0 / 0 | 0 |
| conformance-named | 1 | 1 | 0 | 0 | 0 | 1 | 1 / 0 | 0 |
| lessons-checked | 1 | 1 | 0 | 0 | 0 | 1 | 1 / 0 | 0 |
| prior-work-checked | 1 | 1 | 0 | 0 | 0 | 1 | 1 / 0 | 0 |
| question-grounded-gate | 0 | 0 | 0 | 1 | 1 | 0 | 0 / 0 | 0 |
| build-budget | 0 | 0 | 0 | 2 | 2 | 0 | 0 / 0 | 0 |
| landing-alert | 0 | 0 | 0 | 2 | 2 | 0 | 0 / 0 | 2 |
| ALL | 2830 | 1464 | 1366 | 326 | 273 | | 162 / 595 | 50 |

How to read it. Marked wrong = a verdict someone recorded that the block stopped reasonable work. Not marked wrong = nobody recorded a verdict against it; it is not proof of a real slip. A verdict carries no main/subagent split, so the split is of blocks only. Raw counts are inflated: the agent-report reader (hook-riders blocks_hit_check) records the same agent report again at every later stop of that agent and puts it on every check the report names, so 137 for source-shell-write is 103 distinct, 3 of them since the switch.

Causes, from 2043 tool refusals in 450 transcripts (Stop gates leave no refusal there): checkout-holder 396 another build compiles the crate, 107 a batch follows a refused edit, 23 uncommitted by another writer. one-file-search 224 line range, 75 pattern, 37 a path held in a variable or loop (about 22 of those point outside every repo). crate-folder 134 in one burst on 12-24. source-shell-write 159 ambiguous quoting, 51 a word matched cp or rm, 24 git beside export, 23 check timed out: none of these four after 12-24; 27 a commit held after a call the check could not finish: 24 of them on 12-26 and 12-27. hook-entry-run 39 unread shell, none after 12-24. source-discovery 31 ambiguous quoting, 15 of them after the switch.

**Fixes ready, held for a Rust build (2026-12-27).** The live hooks are Rust and the JavaScript twin must land with it, so nothing was committed. Each patch below: STATE: written against ae1c7b68, `git apply --check` passes, rustfmt parses it. Rust NOT compiled and NOT tested: no Rust build was allowed. Not in the tree.

### 1. Landing alert forgets a [no-alert: reason] answer
Cause: the tag only skipped the check for that one reply; the listed commits were never recorded as told, so the next reply without the tag was held for them. The patch records them. A commit listed later still holds; open-bug blocks are untouched. JavaScript half run in a scratch copy: before 55 passed 1 failed, after 56 passed. Run: `node hooks/land-alert.test.mjs`, `cargo test -p hook-land-alert --test parity`.

```diff
diff -ruN a/hooks/land-alert.mjs b/hooks/land-alert.mjs
--- a/hooks/land-alert.mjs	2026-12-27 10:54:23.635885300 -0600
+++ b/hooks/land-alert.mjs	2026-12-27 11:01:29.479064900 -0600
@@ -91,8 +91,8 @@
   const reply = closingReply(p, lastAssistant);
   const listed = missedListed(root, p.session_id, tx, reply);
   const alert = turnAlert(root, tx, turnStartMs, reply) + listed.alert;
-  if (!alert) process.exit(0);
   listed.record();
+  if (!alert) process.exit(0);
   process.stderr.write(alert + triageFooter());
   process.exit(2); // block-once (rigid) — the same ratchet as request-gate / flush
 }
diff -ruN a/hooks/land-alert.test.mjs b/hooks/land-alert.test.mjs
--- a/hooks/land-alert.test.mjs	2026-12-27 10:54:23.654060100 -0600
+++ b/hooks/land-alert.test.mjs	2026-12-27 11:01:29.480173800 -0600
@@ -9,6 +9,7 @@
 import { join, dirname } from 'node:path';
 import { tmpdir } from 'node:os';
 import { fileURLToPath } from 'node:url';
+import { writeTurnState } from './lib.mjs';
 
 const HOOK = fileURLToPath(new URL('./land-alert.mjs', import.meta.url));
 // Each test gets its own turn-state dir so dedup state is isolated between cases.
@@ -276,6 +277,24 @@
   expect('a sha named only in the reply being judged is not counted as announced earlier', run(d, { transcript_path: tx }, makeTurnStateDir()).code, 2);
 }
 
+// ─── KIT-T2435: a waiver answers for every commit listed so far, not for one reply ───
+{
+  const d = makeRepo();
+  const tsDir = makeTurnStateDir();
+  process.env.CLAUDE_KIT_TURN_STATE = tsDir;
+  const userTs = new Date(Date.now() - 10000).toISOString();
+  const root = execFileSync('git', ['rev-parse', '--show-toplevel'], { cwd: d, encoding: 'utf8' }).trim();
+  const list = (...shas) => writeTurnState(root,{ listed: shas }, 'landed-notice-s1');
+  const stop = (reply) => run(d, { session_id: 's1', transcript_path: writeTranscript(d, 'go', reply, userTs) }, tsDir).code;
+  const [first, second] = ['0123456789abcdef0123456789abcdef01234567', '89abcdef0123456789abcdef0123456789abcdef'];
+  list(first);
+  expect('a waived reply passes', stop('The helper finished. [no-alert: not his work]'), 0);
+  expect('the next reply is not held for a commit already waived', stop('Nothing more to report.'), 0);
+  list(first, second);
+  expect('a commit listed after the waiver still holds a stop', stop('Nothing more to report.'), 2);
+  delete process.env.CLAUDE_KIT_TURN_STATE;
+}
+
 // ─── KIT-T1144: the block names `t receipt`, and records what it listed for the command's default boundary ───
 {
   const d = makeRepo();
diff -ruN a/hooks/lib/listed-unnamed.mjs b/hooks/lib/listed-unnamed.mjs
--- a/hooks/lib/listed-unnamed.mjs	2026-12-27 10:54:23.632887000 -0600
+++ b/hooks/lib/listed-unnamed.mjs	2026-12-27 11:01:29.478056400 -0600
@@ -1,7 +1,8 @@
 // listed-unnamed — the commits the prompt-time notice (landed-notice) listed for this session that no reply has named.
 // The closing reply is held once per commit until it names it, whether or not this turn committed anything (KIT-T2428).
 //
-//   missedListed(root, session, transcript, reply) -> { alert, record() }; alert is '' when nothing is missed
+//   missedListed(root, session, transcript, reply) -> { alert, record() }; alert is '' when nothing is missed or the
+//   reply carries [no-alert: ...]; that answers for every commit listed so far, so record() keeps those as told too
 
 import { namedInReply, unsaidIn } from './announced-landings.mjs';
 import { readTurnState, writeTurnState } from '../lib.mjs';
@@ -15,12 +16,14 @@
   const slot = `land-listed-${safe}`;
   const told = new Set(readTurnState(root, slot)?.told ?? []);
   const listed = (readTurnState(root, `landed-notice-${safe}`)?.listed ?? []).filter((sha) => !told.has(sha)).map((sha) => ({ sha }));
-  const unnamed = listed.length && !NO_ALERT.test(reply) ? unsaidIn(transcript, listed) : [];
+  const unnamed = listed.length ? unsaidIn(transcript, listed) : [];
   const answered = new Set(namedInReply(unnamed, reply).map((c) => c.sha));
   const missed = unnamed.filter((c) => !answered.has(c.sha));
   if (!missed.length) return { alert: '', record: () => {} };
+  const record = () => writeTurnState(root, { told: [...told, ...missed.map((c) => c.sha)] }, slot);
+  if (NO_ALERT.test(reply)) return { alert: '', record };
   const shown = missed.slice(0, MAX_SHOWN).map((c) => c.sha.slice(0, SHORT_SHA)).join(', ');
   const alert = `\n⚑ LANDING ALERT — the prompt-time notice listed ${missed.length} commit(s) no reply has named: ${shown}.\n`
     + '  Name each in the reply with what it does, or write "[no-alert: <reason>]" (KIT-T2428).\n';
-  return { alert, record: () => writeTurnState(root, { told: [...told, ...missed.map((c) => c.sha)] }, slot) };
+  return { alert, record };
 }
diff -ruN a/rust/crates/hook-land-alert/src/lib.rs b/rust/crates/hook-land-alert/src/lib.rs
--- a/rust/crates/hook-land-alert/src/lib.rs	2026-12-27 10:54:23.597766700 -0600
+++ b/rust/crates/hook-land-alert/src/lib.rs	2026-12-27 11:01:29.480748400 -0600
@@ -165,10 +165,13 @@
         let reply = if jstext::trim(carried).is_empty() { turn.last_assistant.clone().unwrap_or_default() } else { carried.to_string() };
         let listed = missed_listed(call, &root, &digest.shas_said(), &reply);
         let mut answer = turn_alert(call, &digest, &root, turn.turn_start_ms, &reply)?;
-        if listed.alert.is_empty() || call.time_is_up() {
+        if call.time_is_up() {
             return Ok(answer);
         }
         listed.record(call, &root);
+        if listed.alert.is_empty() {
+            return Ok(answer);
+        }
         let footer = triage_footer(&call.transcript());
         let turns_text = answer.refusal.take().map_or_else(String::new, |text| text.strip_suffix(&footer).map_or_else(|| text.clone(), str::to_string));
         Ok(Answer { refusal: Some(format!("{turns_text}{}{footer}", listed.alert)), ..answer })
diff -ruN a/rust/crates/hook-land-alert/src/listed.rs b/rust/crates/hook-land-alert/src/listed.rs
--- a/rust/crates/hook-land-alert/src/listed.rs	2026-12-27 10:54:23.585046900 -0600
+++ b/rust/crates/hook-land-alert/src/listed.rs	2026-12-27 11:01:29.480173800 -0600
@@ -16,12 +16,13 @@
     pub alert: String,
     slot: String,
     told: Vec<String>,
+    is_new: bool,
 }
 
 impl Missed {
-    /// Keeps the commits as told, so each holds one stop.
+    /// Keeps the commits as told, so each holds one stop, and none once a reply waived it.
     pub fn record(&self, call: &Call, root: &str) {
-        if !self.alert.is_empty() {
+        if self.is_new {
             turn_store(call).write(root, &json!({ "told": self.told }), &self.slot);
         }
     }
@@ -39,12 +40,16 @@
     let mut told = strings(turns.read(root, &slot), "told");
     let listed = strings(turns.read(root, &format!("landed-notice-{safe}")), "listed");
     let waived = Regex::new(r"(?i)\[no-?alert(?-u:\b)").is_ok_and(|re| re.is_match(reply));
-    let commits: Vec<Commit> = listed.into_iter().filter(|sha| !waived && !told.contains(sha)).map(|sha| Commit { sha, ..Commit::default() }).collect();
+    let commits: Vec<Commit> = listed.into_iter().filter(|sha| !told.contains(sha)).map(|sha| Commit { sha, ..Commit::default() }).collect();
     let unnamed = unannounced(commits, said);
     let answered: Vec<String> = named_in_reply(unnamed.clone(), reply).into_iter().map(|c| c.sha).collect();
     let missed: Vec<String> = unnamed.into_iter().map(|c| c.sha).filter(|sha| !answered.contains(sha)).collect();
     if missed.is_empty() {
-        return Missed { alert: String::new(), slot, told };
+        return Missed { alert: String::new(), slot, told, is_new: false };
+    }
+    if waived {
+        told.extend(missed);
+        return Missed { alert: String::new(), slot, told, is_new: true };
     }
     let shown = missed.iter().take(MAX_SHOWN).map(|sha| sha.get(..SHORT_SHA).unwrap_or(sha)).collect::<Vec<_>>().join(", ");
     let alert = format!(
@@ -52,5 +57,5 @@
         missed.len()
     );
     told.extend(missed);
-    Missed { alert, slot, told }
+    Missed { alert, slot, told, is_new: true }
 }
diff -ruN a/rust/crates/hook-land-alert/tests/parity.rs b/rust/crates/hook-land-alert/tests/parity.rs
--- a/rust/crates/hook-land-alert/tests/parity.rs	2026-12-27 10:54:23.616317200 -0600
+++ b/rust/crates/hook-land-alert/tests/parity.rs	2026-12-27 11:01:29.481759100 -0600
@@ -89,6 +89,24 @@
     assert_eq!(after_a_notice("The helper finished. [no-alert: not his work]"), 0);
 }
 
+#[test]
+fn a_waiver_answers_for_every_commit_listed_so_far() {
+    let side = Side::new("waived");
+    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
+    let turns = kit_store::turn_state::TurnStore { dir: format!("{}/state", side.dir), uid: None, dry_run: false };
+    let list = |shas: &[&str]| turns.write(&side.repo, &json!({ "listed": shas }), "landed-notice-s");
+    let held = |reply: &str| {
+        side.write("t.jsonl", &jsonl(&[user("go"), assistant(reply)]));
+        call(&side).run(CHECK).expect("a verdict").is_refusal()
+    };
+    let (first, second) = ("0123456789abcdef0123456789abcdef01234567", "89abcdef0123456789abcdef0123456789abcdef");
+    list(&[first]);
+    assert!(!held("The helper finished. [no-alert: not his work]"));
+    assert!(!held("Nothing more to report."), "a commit already waived");
+    list(&[first, second]);
+    assert!(held("Nothing more to report."), "a commit listed after the waiver");
+}
+
 /// The transcript may not hold the reply being judged yet: its newest entry is then an earlier reply (KIT-T2436).
 #[test]
 fn a_reply_not_yet_in_the_transcript_leaves_the_earlier_naming_standing() {
```

### 2. Red-test check fires on a fault already repaired in the reply
Cause: it read a repair only inside the sentence that names the red test. The patch lets a following repair sentence on the same line answer it; negated, future and re-failed repairs do not count. JavaScript half: before 72 passed 4 failed, after red-test-dispatch 76 passed and open-fault-dispatch 56 passed. Run: `node hooks/red-test-dispatch.test.mjs`, `cargo test -p hook-reply-rules --test texts`, `cargo test -p hook-red-test-dispatch`.

```diff
diff --git a/hooks/lib/red-test-report.mjs b/hooks/lib/red-test-report.mjs
index 5581fec6..52270cdf 100644
--- a/hooks/lib/red-test-report.mjs
+++ b/hooks/lib/red-test-report.mjs
@@ -9,7 +9,8 @@
 // text never count. A capture command is read raw (its text sits inside quotes). A sentence that describes a fix
 // ("fixed", "now passes", "green"), a negated count ("0 failed", "no failures"), a conditional description of an
 // assertion ("fails if", "fails when", "fails unless", "would fail") or test-writing talk ("write the failing test
-// first", "should fail") is no report.
+// first", "should fail") is no report. Nor is a failure whose own line goes on to say it was repaired ("I've given it the
+// same fix").
 
 import { ownVoice } from './prose-ask.mjs';
 
@@ -41,6 +42,11 @@ const NOT_A_REPORT = [
   /\bnegative control\b/i,
 ];
 
+const REPAIR = /\b(?:given|gave|applied)\s+(?:it|them|both)\s+(?:(?:the|a)\s+)?(?:\w+\s+)?(?:fix|repair)\b|\b(?:fixed|repaired)\s+(?:it|them|both)\b|\b(?:it|they)(?:['’]s|['’]re| is| are)?\s+(?:now\s+)?(?:fixed|repaired|now pass(?:es)?)\b/i;
+const UNREPAIRED = /\b(?:not|never|still|yet|if|once|unless|will|would|should|could|can|must|to)\b|n['’]t\b|['’]ll\b/i;
+const SEVERAL = /\b(?:them|both|they)\b/i;
+const GOES_ON = /^(?:it|they|both|that|this)\b/i;
+
 const FIX_EXPLANATIONS = [
   /\b(?:fix|repair)\w*\s+agent\b[^.!?\n]*\b(?:running|dispatched|working|in flight|queued|on it|owns|already)\b/i,
   /\b(?:already|currently)\s+(?:running|dispatched|being fixed|in flight|owned|has an? (?:fix|owner))\b/i,
@@ -62,14 +68,38 @@ const phraseOf = (sentence) => {
   return null;
 };
 
+const reportOf = (sentence) => {
+  if (!TEST_NOUN.test(sentence) || isFixDescription(sentence) || NOT_A_REPORT.some((re) => re.test(sentence))) return null;
+  const phrase = phraseOf(sentence);
+  return phrase ? { sentence, phrase } : null;
+};
+
+const isRepair = (sentence) => REPAIR.test(sentence) && !UNREPAIRED.test(sentence) && !phraseOf(sentence);
+
+// The reports of one line of a reply. A repair answers the report it follows, "both" or "them" every report before it on
+// the line; the sentences between report and repair must go on about the test ("It ...").
+function unrepairedOn(line) {
+  const open = [];
+  let sameSubject = false;
+  for (const sentence of line.split(SENTENCE_BREAK).map(squash).filter(Boolean)) {
+    const report = reportOf(sentence);
+    if (report) {
+      open.push(report);
+      sameSubject = true;
+    } else if (sameSubject && isRepair(sentence)) {
+      open.splice(SEVERAL.test(sentence) ? 0 : -1);
+      sameSubject = false;
+    } else {
+      sameSubject &&= GOES_ON.test(sentence);
+    }
+  }
+  return open;
+}
+
 export function redTestReports(text, { raw = false } = {}) {
   if (typeof text !== 'string' || !text) return [];
-  const body = raw ? text : ownVoice(text);
-  return body.split(SENTENCE_BREAK).map(squash).filter(Boolean).flatMap((sentence) => {
-    if (!TEST_NOUN.test(sentence) || isFixDescription(sentence) || NOT_A_REPORT.some((re) => re.test(sentence))) return [];
-    const phrase = phraseOf(sentence);
-    return phrase ? [{ sentence, phrase }] : [];
-  });
+  if (raw) return text.split(SENTENCE_BREAK).map(squash).filter(Boolean).map(reportOf).filter(Boolean);
+  return ownVoice(text).split('\n').flatMap(unrepairedOn);
 }
 
 export const explainsFix = (text) => typeof text === 'string' && FIX_EXPLANATIONS.some((re) => re.test(ownVoice(text)));
diff --git a/hooks/red-test-dispatch.test.mjs b/hooks/red-test-dispatch.test.mjs
index e339dfb8..3f273817 100644
--- a/hooks/red-test-dispatch.test.mjs
+++ b/hooks/red-test-dispatch.test.mjs
@@ -38,6 +38,13 @@ const REPORTS = [
   ['a kebab-named test that fails', 'The fence-preview-test example fails on seed 7.'],
   ['a bare count of failing tests', '3 tests fail on main.'],
   ['a failing list after a colon', 'The share-cards tests are failing: card-spec.'],
+  ['a failure under load with no repair named', 'One test failed only while several test programs ran at once and passes alone.'],
+  ['a repair of another thing after it', 'The lanes test fails. The door was hung wrong. I\'ve fixed it.'],
+  ['another test said to be fixed after it', 'The lanes test fails. The parser test is fixed.'],
+  ['a repair not made', 'The lanes test fails. I haven\'t given it the same fix.'],
+  ['a repair still to come', 'The lanes test fails. It will be fixed tomorrow.'],
+  ['a repair that did not hold', 'The lanes test fails. I gave it a fix and it failed again.'],
+  ['a repair on another line', '- The lanes test fails.\n- I\'ve fixed it.'],
 ];
 const NOT_REPORTS = [
   ['a fixed test', 'The lanes test was failing; it is fixed and passes now.'],
@@ -61,12 +68,16 @@ const NOT_REPORTS = [
   ['a fails-unless description of a test', 'The render test fails unless every card sits inside its square.'],
   ['a would-fail description of a test', 'The new share-cards test would fail on the old layout.'],
   ['a should-fail-if description of a test', 'The share-cards test should fail if a photo leaves its frame.'],
+  ['a failure the next sentences explain and repair (KIT-T2435)', '- That same run showed a second portal test failing in two of the four. It was dropping the marble on a portal that hadn\'t loaded yet, so it\'s a fault in the test and not in the game. I\'ve given it the same fix, and it\'s being rerun four at a time.'],
+  ['a failure repaired in the next sentence', 'The lanes test failed on main. I have fixed it.'],
+  ['two failures repaired together', 'The lanes test fails. The parser test fails too. I fixed both.'],
 ];
 
 try {
   for (const [name, text] of REPORTS) ok(`scanner flags ${name}`, redTestReports(text).length > 0);
   for (const [name, text] of NOT_REPORTS) ok(`scanner passes ${name}`, redTestReports(text).length === 0);
   ok('scanner reads a capture command raw (text inside quotes)', redTestReports('cap bug "the rebaked test is red" --project x', { raw: true }).length === 1);
+  ok('one repair answers only the failure it follows', redTestReports('The lanes test fails. The parser test fails. I\'ve fixed it.').map((r) => r.sentence).join() === 'The lanes test fails.');
   ok('explainsFix: a running fix agent', explainsFix('The fix agent for the lanes test is already running.'));
   ok('explainsFix: an ordinary reply is no explanation', !explainsFix('The lanes tests fail.'));
 
diff --git a/rust/crates/hook-reply-rules/src/red_test_report.rs b/rust/crates/hook-reply-rules/src/red_test_report.rs
index 9e196145..a43911cb 100644
--- a/rust/crates/hook-reply-rules/src/red_test_report.rs
+++ b/rust/crates/hook-reply-rules/src/red_test_report.rs
@@ -51,22 +51,57 @@ fn phrase_of(sentence: &str) -> Option<String> {
     RED_PHRASES.iter().find_map(|re| re.find(&bare).ok().flatten().map(|m| m.as_str().to_string()))
 }
 
-/// The sentences that name a test and say it fails, oldest first. `raw` reads a capture command as it is, quotes and
-/// code included; a reply is read in its own voice.
-pub fn red_test_reports(text: &str, raw: bool) -> Vec<RedReport> {
-    if text.is_empty() {
-        return Vec::new();
-    }
+fn report_of(sentence: &str) -> Option<RedReport> {
     let test_noun = pattern!(
         r"(?i)\b(?:tests?|test files?|test suites?|suites?|specs?|assertions?|probes?)\b|\.test\.[a-z]+\b|\btests/|\btest_\w+|\b\w+_tests?\b|\bcargo test\b"
     );
-    let body = if raw { text.to_string() } else { own_voice(text) };
-    sentences(&body)
-        .into_iter()
-        .map(squash)
-        .filter(|sentence| !sentence.is_empty() && test_noun.is_match(sentence) && !no_report(sentence))
-        .filter_map(|sentence| phrase_of(&sentence).map(|phrase| RedReport { sentence, phrase }))
-        .collect()
+    if !test_noun.is_match(sentence) || no_report(sentence) {
+        return None;
+    }
+    phrase_of(sentence).map(|phrase| RedReport { sentence: sentence.to_string(), phrase })
+}
+
+/// The sentence says the thing just spoken of was repaired.
+fn is_repair(sentence: &str) -> bool {
+    pattern!(
+        r"(?i)\b(?:given|gave|applied)\s+(?:it|them|both)\s+(?:(?:the|a)\s+)?(?:\w+\s+)?(?:fix|repair)\b|\b(?:fixed|repaired)\s+(?:it|them|both)\b|\b(?:it|they)(?:['’]s|['’]re| is| are)?\s+(?:now\s+)?(?:fixed|repaired|now pass(?:es)?)\b"
+    )
+    .is_match(sentence)
+        && !pattern!(r"(?i)\b(?:not|never|still|yet|if|once|unless|will|would|should|could|can|must|to)\b|n['’]t\b|['’]ll\b").is_match(sentence)
+        && phrase_of(sentence).is_none()
+}
+
+fn squashed_sentences(text: &str) -> impl Iterator<Item = String> + '_ {
+    sentences(text).into_iter().map(squash).filter(|sentence| !sentence.is_empty())
+}
+
+/// The reports of one line of a reply. A repair answers the report it follows, "both" or "them" every report before it
+/// on the line; the sentences between report and repair must go on about the test ("It ...").
+fn unrepaired_on(line: &str) -> Vec<RedReport> {
+    let mut open: Vec<RedReport> = Vec::new();
+    let mut same_subject = false;
+    for sentence in squashed_sentences(line) {
+        if let Some(report) = report_of(&sentence) {
+            open.push(report);
+            same_subject = true;
+        } else if same_subject && is_repair(&sentence) {
+            let several = pattern!(r"(?i)\b(?:them|both|they)\b").is_match(&sentence);
+            open.truncate(if several { 0 } else { open.len() - 1 });
+            same_subject = false;
+        } else {
+            same_subject = same_subject && pattern!(r"(?i)^(?:it|they|both|that|this)\b").is_match(&sentence);
+        }
+    }
+    open
+}
+
+/// The sentences that name a test and say it fails, oldest first, those a reply goes on to say were repaired left out.
+/// `raw` reads a capture command as it is, quotes and code included; a reply is read in its own voice.
+pub fn red_test_reports(text: &str, raw: bool) -> Vec<RedReport> {
+    if raw {
+        return squashed_sentences(text).filter_map(|sentence| report_of(&sentence)).collect();
+    }
+    own_voice(text).split('\n').flat_map(unrepaired_on).collect()
 }
 
 /// True when the reply says a fix agent already runs or the failure is already owned.
```

### 3. Saved-log reads refused (one-file-search)
Cause: the three marked refusals read files in the temp folder, outside every repo, which the rule allows. The gate could not resolve `$TEMP` or a loop variable. The preamble therefore could not have prevented them. The patch resolves the temp variable. Run: `cargo test -p hook-query-gate --test outside_names`, `--test cd_paths`, `--test parity`.
STILL OPEN, not written: a `for f in <plain words>` variable; and the preamble words (rust/crates/hook-orient/src/notices.rs RETRIEVAL, hook-core/src/strictness.rs HABITS, hooks/lib/agent-gate-guide.mjs with rust/crates/kit-store/src/agent_gate_guide.rs), which should say that a file outside every repo passes when its path is written out.

```diff
diff -ruN a/rust/crates/hook-query-gate/src/judge.rs b/rust/crates/hook-query-gate/src/judge.rs
--- a/rust/crates/hook-query-gate/src/judge.rs	2026-12-27 10:54:23.690770500 -0600
+++ b/rust/crates/hook-query-gate/src/judge.rs	2026-12-27 11:01:29.482759200 -0600
@@ -7,10 +7,11 @@
 use kit_shell::git_subcommand::git_command;
 use kit_shell::js;
 use kit_shell::judges::redirect_operands::without_redirects;
-use kit_shell::shell_segments::shell_tokens;
+use kit_shell::shell_segments::{shell_of_tool, shell_tokens};
 use kit_shell::judges::search_outside::{targets_outside_repos, unresolved_target_note};
 use kit_shell::judges::search_targets::{search_paths, targets_only_files};
 use kit_shell::judges::store_search::{file_operands, has_glob, is_item_path, is_pattern_search};
+use kit_shell::temp_variables::expand_temp_variable;
 use regex::Regex;
 
 use crate::awk_program::awk_tool;
@@ -159,7 +160,9 @@
         } else {
             found.files.iter().map(|f| slashed(&resolve(Style::native(), cwd, &[f]))).collect()
         };
-        if self.grep_input.is_some() || exempt_files(&files, &self.root, cwd, env) {
+        let shell = shell_of_tool(self.call.payload.tool_name());
+        let read: Vec<String> = named.iter().map(|f| resolve(Style::native(), cwd, &[&expand_temp_variable(f, &self.command, shell, env)])).collect();
+        if self.grep_input.is_some() || exempt_files(&files, &self.root, cwd, env) || exempt_files(&read, &self.root, cwd, env) {
             return None;
         }
         let searched = found.pattern.clone().or_else(|| self.pattern_of(command));
diff -ruN a/rust/crates/hook-query-gate/tests/outside_names.rs b/rust/crates/hook-query-gate/tests/outside_names.rs
--- a/rust/crates/hook-query-gate/tests/outside_names.rs	1969-12-31 18:00:00.000000000 -0600
+++ b/rust/crates/hook-query-gate/tests/outside_names.rs	2026-12-27 11:01:12.735466400 -0600
@@ -0,0 +1,32 @@
+//! A read of a file the command names through the OS temp variable is judged by the folder the variable holds.
+
+use hook_core::testing::{TempDir, TestCall};
+use hook_query_gate::CHECK;
+use serde_json::json;
+
+#[test]
+fn a_file_under_the_temp_variable_is_outside_every_repo() {
+    let temp = TempDir::new("query-gate-temp");
+    // This crate's folder: inside an adopted repository.
+    let repo = env!("CARGO_MANIFEST_DIR");
+    temp.write("out/run.txt", "x\n");
+    let refused = |folder: &str, command: &str| {
+        let call = TestCall::new(json!({
+            "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": repo,
+            "tool_input": { "command": command },
+        }))
+        .cwd(repo)
+        .env("TEMP", folder)
+        .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
+        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
+        call.run(CHECK).expect("never a fault").is_refusal()
+    };
+    let outside = temp.path("out");
+    for read in ["tail -n 5 \"$TEMP/run.txt\"", "grep -n FAILED \"${TEMP}/run.txt\""] {
+        assert!(!refused(&outside, read), "{read}");
+        assert!(refused(repo, read), "the variable holds a repository's folder: {read}");
+    }
+    for changed in ["TEMP=src; tail -n 5 \"$TEMP/run.txt\"", "eval \"$X\"; tail -n 5 \"$TEMP/run.txt\"", "tail -n 5 \"$OTHER/run.txt\""] {
+        assert!(refused(&outside, changed), "{changed}");
+    }
+}
```

### 4. Held, with cause
- framework-drift-stop: most of the latest blocks are the moved-pin hold in rust/crates/hook-framework-drift-stop/src/pins.rs. It has no exemption while the session's own live agents still commit in that submodule, so every new framework commit blocks the next reply. Waiting until those agents end changes when a rule applies: Chris decides.
- source-shell-write, 17 of 28 wrong firings since 12-25: commit lines with a leading cd, `git -C` or a pipe. KIT-T2366 and KIT-T2415 call accepting them a loosening: Chris decides.
- source-discovery: valid nested quoting (`"$(cmd "$x")"`, `case`) is read as ambiguous by the shared shell reader in kit-shell. Not fixed.
- hook-entry-run: reads a hook file name inside heredoc text written to a temp file as a hook being run (hit once more today). Not fixed.
- Count fault: hook-riders/src/blocks_hit_check.rs records the same agent report again at every stop (137 rows, 103 distinct). Not fixed.
- framework-drift-stop is also the largest time cost: 456 runs, median 6011 ms, 18,486 programs. Not diagnosed.
- KIT-D234 line in RULES: not added. The block is 6391 of 6400 characters, so the size limit does not allow it.

Second round, all on main. Under KIT-D235: 60474301, a moved submodule version lets replies pass while an agent of the session that wrote in that submodule still runs, and holds the first stop after the last one ends, is cut off or is silent for 90 minutes; the note names the agent it waits for. 065d021d, the commit forms (KIT-T2402). Also e11f8163 (KIT-T1856, a build past its edit wait keeps its place), 756035c7 (KIT-T2439, the per-prompt note names a bold label that opens a list; what the check refuses is unchanged) and b2652261 (KIT-T2411, one read of the transcript per agent stop).
Checked live on the runtime published from 8a159b97: a commit typed after a folder change passed beside another writer's marked file; the same commit chained with two more commands was refused. The moved-version stop is covered by tests only: a subagent cannot make the main thread stop.
Tests: hook-framework-drift-stop pins 3 and in_progress 8; hook-commit-gate parse and held_index; hook-reply-rules files 2; hooks/reply-shape-notice 18; scripts/broker build-parked, build-slot, build-queue, build-status, build-grant, build-wait.
Left alone, each needs a ruling: the prompt notice that lists unpushed commits older than the session; the size limit of the standing-rules block; how long a build waits for another writer's edit (KIT-T1856).

## History
- [2026-12-27 16:33] (created) bug — Repeated red blocks reach Chris: fix the causes by frequency, in the preamble or the checks
