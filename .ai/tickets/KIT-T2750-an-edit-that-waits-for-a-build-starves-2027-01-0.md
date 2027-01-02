---
id: KIT-T2750
title: An edit that waits for a build starves: 2027-01-02 05:56-07:00Z in marblequest one edit of blocks/mod.rs was refused 9 times after 234-239…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:47:34Z
updated: 2027-01-02T07:02:34Z
---

## Description
An edit that waits for a build starves: 2027-01-02 05:56-07:00Z in marblequest one edit of blocks/mod.rs was refused 9 times after 234-239 s each (pids 63968, 67436, 65748, 29260, 62888, 63204), because a queued build starts the moment the running one ends, ahead of the edit that has waited four minutes. Wanted: an edit refused at the limit keeps its place, so that no build of its crate starts before its resend lands or a short time is over. Second: when the first edit of a message is refused, each of the others prints the full triage text (18 edits = about 20k tokens); one line each would do.

kit-bug-shape: cap:bug:an-edit-that-waits-for-a-build-starves-2027-01-0:f2aa7160
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A resend of a refused edit is judged by its first ask, by queued builds and by the edit wait; a writer that does not resend holds no build

## Plan
1.

## Notes
Handoff (2027-01-02, worker a90710d8467000d7e, ended at the context size limit; no code changed).

Jobs: KIT-T2750 first (publish on its own), then KIT-T2748, then KIT-T2749; one publish for T2750 and one for the other two; hand back the runtime sha.

State (read in code; the resend gaps are estimated from the text log, not measured in the raw log):
1. The place is lost on a resend. `write_window.rs open_window` keeps `begun` only from a live window; the refusal at the limit (`hook-holder-beat/src/edit_wait.rs:119`, `build_write_hold.rs note_refused_edit`) writes a window of REFUSED_WINDOW_S = 10 s. Resend gaps for blocks/mod.rs look like 7 to 45 s, so `begun` restarts and builds that asked meanwhile no longer park.
2. The edit side also uses the resend's own time: `EditWaiter::queued_ahead` (edit_wait.rs:66) passes `call.clock.now_ms`, so builds queued since the first try count as ahead. Both sides need the one kept place.
3. Not checked: `park_cap_ms` is START_WAIT_MS = 630 s (kit-build/src/run.rs:259); whether a parked build burns it while a running compile still holds the file, then goes `waitedOut` (queue.rs:298) and starts first. Worked case: the `cargo check -p marblequest --lib` of 06:31:27 booked 2 min 56 s for an edit, then started.
4. Not checked: round members skip the start gate (queue.rs 256 to 285; round.rs, share.rs unread).
5. A writer's own builds never park for its own edit (`blocking_windows` excludes the writer). Count it; do not change it without a ruling.

Ruling limit: KIT-D236 (a build that asked before an edit began is never pushed back) and KIT-D238 stand. The coordinator's "before the next queued compile, always" reaches past them; the `edits_first` switch that does that is off and KIT-T2529 says turning it on needs Chris. Leave it off; count the builds that started ahead of a waiting edit as asked-before versus causes 1, 3, 4, 5 from `~/.claude/claude-kit-state/build-log/2027-01-02.jsonl` and hand the asked-before class back.

Next: (a) failing test with explicit now_ms on `StartGate` and `write_window`, as kit-build/tests/edits_first.rs does: edit refused, resent after more than 10 s, a build that asked in between stays parked; negatives: a build that asked before the first try is not parked; a place with no resend, a stopped turn or a landed edit parks nothing later. (b) On the refusal at the limit keep the window for a resend time taken from measured gaps or BATCH_REFUSAL_S (30 s, batch_refusal.rs:20); make `note_refused_edit` return the kept `begun` and let `queued_ahead` use it. (c) The ticket's second item (one line per batch refusal) lives in `hook-holder-beat/src/lib.rs` (`follows_a_refusal`, `batch_text`), which holds another writer's uncommitted edit: not done.

Files: rust/crates/hook-holder-beat/src/edit_wait.rs, rust/crates/kit-broker/src/slots/build_write_hold.rs, rust/crates/kit-broker/src/slots/write_window.rs, rust/crates/kit-build/tests/edits_first.rs (outside the brief's paths). Build log copy: target/t2750-log.txt.

KIT-T2748: its failing test is still uncommitted in rust/crates/kit-api/tests/runs.rs; its own Handoff holds the steps. Extra findings: the job in kit-base/src/runner/job.rs allows breakaway, so the run needs one without it; spare shared compiler servers (mspdbsrv.exe, sccache.exe) when ending a run's processes.

Done (2027-01-02). A refused edit now keeps its place by its first ask (kit-broker/src/slots/edit_place.rs), for 900 s from the latest refusal, the first ask never moving (read so: counted from the first ask, an hour of retries would lapse after three tries). The next window of that file and writer begins at the first ask, so builds that asked later wait for the resend, and the edit side judges "queued ahead" by the same time. The place holds no build by itself: the 10 s window after a refusal is unchanged, so a build may still start between a refusal and the resend when the running one ends in that gap; the resend then waits that one out and no other. A landed edit or a stopped turn drops the place.

Evidence: failing test first, slots::tests_place::a_resend_keeps_the_place_of_the_first_ask; kit-broker tests_place, tests_files, tests_queue::a_build_waits: 12 passed; hook-holder-beat wait (17) and running_build (11) passed.

Not done: one line per batch refusal (hook-holder-beat/src/lib.rs holds another writer's edit); a parked build's 630 s cap still counts while it is parked, and round members skip the start gate (neither checked); shell calls that rewrite trees keep their old place rule.

Fixed by 80d02812, published as runtime 80d02812. A following commit adds the test of a resend chain past 900 s (tests_place, 5 passed).

## History
- [2027-01-02 06:47] (created) bug — An edit that waits for a build starves: 2027-01-02 05:56-07:00Z in marblequest one edit of blocks/mod.rs was refused 9 times after 234-239…
- [2027-01-02 07:02] (comment) criterion added: A resend of a refused edit is judged by its first ask, by queued builds and by the edit wait; a writer that does not resend holds no build
- [2027-01-02 07:02] (status) todo → review
- [2027-01-02 07:02] (comment) ticked: A resend of a refused edit is judged by its first ask, by queued builds and by the edit wait; a writer that does not resend holds no build
- [2027-01-02 07:03] (landed) 80d02812 A refused edit keeps its place by its first ask, so a resend is not put behind builds that asked meanwhile (implements K
