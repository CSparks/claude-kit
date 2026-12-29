---
id: KIT-T2466
title: checkout-holder / builds: a one-line compile fix starves behind builds that can only fail on the line it fixes.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T21:15:10Z
updated: 2026-12-27T23:58:03Z
---

## Description
checkout-holder / builds: a one-line compile fix starves behind builds that can only fail on the line it fixes. 2026-12-27 21:08-21:15Z, D:/dev/marblequest moat_keep.rs:33 missing struct field, about nine queued builds, four refusals. ROOT CAUSE candidates: (1) KIT-D236 lets every build that asked earlier go first, with no exception when the crate is already known broken at a file someone is waiting to edit; (2) builds --wait returned free at 21:14:51Z while pid 37048 was still running and about to compile its next target; (3) KIT-T1281 treats a retry of a single refused edit as part of a half-landed batch, though no edit of it had landed. WANTED: when the last build of a crate failed with an error in file F, a waiting edit to F goes before queued builds of that crate.

kit-bug-shape: cap:bug:checkout-holder-builds-a-one-line-compile-fix-st:d44e6d73
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked against the coordinator's transcript of 2026-12-27, 21:08 to 21:16Z (moat_keep.rs:33, six refusals or waits).

**Cause 3, confirmed and fixed.** 21:11:33 the edit was refused for pid 48720; 21:11:53 the identical edit was refused by the marker its own refusal had left, with no build named. Now the marker names the batch's first refused edit (hash of file and text), and that same edit sent again ends the marker and passes. A different edit of the batch, also in the same file, is still refused, so the batch rule stands. The live guard (Rust) and its JavaScript twin do the same.

**Cause 2, confirmed, but the cause differs from the report.** The builds were not between targets. Pid 37048 was 7 s old at 21:14:54, so it started about 21:14:47; the wait said free at 21:14:51. Again at 21:15:47: pid 46256 was 10 s old at 21:15:51. One reading of the wait lists the running builds first, then reads the queue and the free memory (1244 and 1275 ms measured, longer under load), and answered from the first list. A build that started in between was in neither list. The wait now reads the running builds once more, last. The refusal's sentence "it began compiling again (the next target)" was wrong for these two; with the fix it is right except for a start inside the last reading (about 0.1 s).

What is left: between a free answer and the edit (2 to 3 s for a model to send it) a build that asked earlier may still start. That is KIT-D236 as ruled, and cause 1.

**Cause 1, confirmed, NOT built: it changes KIT-D236, Chris's ruling. Proposal for him.**
In those 7 minutes at least six builds that asked earlier ran one after another over a crate that could not compile (pids 7868, 50712, 47812, 48720, 45352, 19064), then 37048 and 46256.

Narrowest change: the kit already marks a crate that does not compile, with its first error and that error's file (hooks/lib/broken-crates.mjs). While that mark stands, a writer waiting to edit exactly THAT file goes before queued builds that compile that crate, also the ones that asked earlier.
- Only the file the mark's first error names. Any other file, and any crate that compiles: KIT-D236 as today.
- A build that runs is never stopped, and the edit never goes in under it: the next queued build waits for it.
- One turn of at most 90 s for each mark, not renewed by asking again. It ends when the edit lands.
- Where: the start check of a queued build (blockingWindows in scripts/broker/write-window.mjs, called from build-window-gate.mjs) skips its "asked earlier" test for such a window. The mark must store the error's file as a field of its own; today it is only inside the text.

Risks:
- The mark is out of date (someone fixed the crate, no check has passed since): queued builds lose up to 90 s, once.
- The writer waits and never sends the edit: the same 90 s.
- The edit does not fix the error: one more failed build, then the next mark gives one more turn.
- The error's file is not always the file to fix (a struct changed in one file breaks its users in another). An edit to the other file gets no precedence.
- An agent that filters its build output down to nothing leaves no mark, so nothing changes for it.

Gain on the case above: the edit would have gone in when the build that ran at 21:08:32 ended, before the other builds, instead of after 21:15:51.

**Cause 1 built (KIT-D238).** The mark of a crate that does not compile now also holds its first failing file and the hash of that file's bytes. While the mark stands, another writer's open edit window on exactly that file parks the queued builds that compile the crate, also those that asked first (`scripts/broker/fix-turn.mjs`, read by `build-window-gate.mjs`).

- One turn of 90 s for each break. A break is the crate, its mark, the file and the bytes that failed. Asking again, or another build failing on the same bytes, renews nothing.
- The turn starts at the first reading at which no other writer's build holds the file. A running build is waited for, never stopped.
- It ends the moment the file's bytes change, so the next build tries the fix. If the crate still fails, the new bytes are a new break with one turn of its own.
- A stale mark gives nothing: bytes changed, crate compiling again, or no check for two hours.
- Every other file and crate keeps the order of KIT-D236.

Marks written before this runtime carry no file and give no turn.

Tests: `scripts/broker/fix-turn.test.mjs` 9 passed (stale mark, edit that never comes, fix that does not cure, other file, running build, the fixer's own build, a real queued build, the wait command). `build-parked` 13, `build-wait` 12, `write-window`, `broken-crates`, `build-write-hold`, `merge-queued` passed; hook-crate-check port tests 6 passed.

`build-wait.test.mjs` failed 4 of 5 runs at 100% processor load on its own dates (a queued build dated 5 s back against a window older tests left open); dated a minute back it passed 5 of 5 at the same load.

Why the fix turn did not act (2026-12-28 evening; log times are UTC, 2026-12-29).

Case 1, the census fix waited 103 s. 03:15:56 a check failed at census.rs:172 and the mark was written. 03:16:12 another writer ran `cargo check ... > file 2>&1; echo exit=$?`; the printed text was `exit=101` and a line count, which crate-check read as a pass: it recorded ok and removed the mark (turn store cratechecks: false at 03:15:56, true at 03:16:12). The census edit, sent 03:16:20, found no mark. Proven.

Case 2, combat/powers/view and combat/ice.rs. A `builds --run "cargo check ..."` that ended exit 101 at 04:50:12 printed four errors; crate-check sees no cargo in a `builds --run` line, so nothing was noted (no record). An earlier mark from 04:49:46 was live and its turn had begun 04:50:12. Proven for the noting; which of those waits a turn would have served is not shown: the mark holds only the first failing file (easel.rs), so view/mod.rs (second in the errors) and ice.rs (named in none of those four) stay outside KIT-D238's "the file named in its error". Those are the half-finished-batch class, which has no ruling.

Third hole: a Bash call that exits non-zero raises PostToolUseFailure, where crate-check was not wired (a658 03:16:59).

Changed: crate-check also runs on PostToolUseFailure; a pass needs cargo's Finished / test result line or an exit status that speaks for the compile (exit 101 printed is never a pass); an unproven call clears only marks whose failing file has changed; a detached run that failed is noted from its saved output, both when `builds --run` sees it end and on `builds --result`, unless the failing file was written after the compile began.

Still not covered: a detached run nobody reads is noted by nothing.

Live after publish (runtime 6b1e5546, then 3a738538): by 05:35Z crate-check had run on a failed shell call once, the live mark (since 05:29:07) carried six further errors and had told its writer, and fix turns started at 05:33:01 and 05:33:03. That a particular turn was owed to the change, and not one the old code would also have given, is not shown.

## History
- [2026-12-27 21:15] (created) bug — checkout-holder / builds: a one-line compile fix starves behind builds that can only fail on the line it fixes.
- [2026-12-27 21:30] (landed) cc05fb70 A refused edit sent again is not refused for its own refusal, and a wait no longer says free over a build that just star
- [2026-12-27 21:39] (landed) ffb70666 Tickets: merging of queued builds, the queue crash, the two red tests, and the wait that said free too early (implements
- [2026-12-27 23:58] (status) todo → review
- [2026-12-27 23:58] (landed) 723b984f A fix to the file a crate fails in goes before that crate's queued builds, once a break and for at most 90 s (implements
