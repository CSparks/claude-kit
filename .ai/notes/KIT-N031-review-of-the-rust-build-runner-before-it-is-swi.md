---
id: KIT-N031
title: Review of the Rust build runner before it is switched on (KIT-T2506)
created: 2026-12-28T05:11:43.611Z
links: []
---

# Review of the Rust build runner before the switch

**Verdict: do not switch it on yet.** Three faults break the main promises: one build per folder, and no file written during a compile. A fourth makes agents wait about twice as long when a crate is broken. The first is confirmed by today's build log. The other three come from reading the source.

**How I checked**
- By reading only. I built, ran and changed nothing.
- I read the committed code at HEAD 0e5b753b, not each commit's diff.
- Line numbers are HEAD's unless marked "working tree". Those marked ~ are approximate.
- While I was reviewing, another writer was changing `queue.rs`, `round.rs`, `carry_out.rs`, `run.rs`, the new `grant_turn.rs` and `tests/grant.rs`, and in `scripts/broker` `build-run.mjs`, `build-slot.mjs` and `build-slot-store.mjs`. That uncommitted work targets finding 1. My comments on it are under finding 1.

Paths are under `D:\dev\claude-kit\rust\crates\` unless given in full.

---

## A. Must be fixed before the switch

### 1. Two builds can compile in the same target folder at once
**Where:** `kit-build\src\queue.rs:157-218`, `kit-build\src\run.rs:160-164`

**Sequence**
1. Build A takes its ticket name (`run.rs:160`), then writes its log start line (161). Its ticket file is only written later, inside `acquire` (`queue.rs:149`).
2. Build B, named a few milliseconds later, writes its ticket first. It looks (162), sees neither A's ticket nor any hold, and takes a hold (209).
3. A writes its ticket and looks before B's hold is visible. A is first by name, so it takes a hold too.
4. After taking the hold, only the edit window is checked again (212). The other holds are not.

**Harm**
- Two holds stand in one folder and only cargo's own lock keeps the compiles apart.
- Both are charged for cores, and one sits blocked with its sources closed.
- No shared compile forms.
- Builds of two different folders can exceed the core budget in the same way.

**How sure: confirmed.** From `C:\Users\Chris Sparks\.claude\claude-kit-state\build-log\2026-12-28.jsonl`, same `target_dir` (a scratch `round-crate`):

| Build | Doors closed (UTC) | Compile start | Compile end | Cores | Recompiled |
|---|---|---|---|---|---|
| `001798434140650-52776-r0` | 05:02:20.751 | 20.849 | 46.846 | 14 | `roundcheck` |
| `001798434140646-46780-r0` | 05:02:20.763 | 20.942 | 46.940 | 14 | nothing |

- Both waited 0 ms, and neither end line has a `round` field.
- The second recompiled nothing yet ended 94 ms after the first, which fits a 26 s wait on cargo's lock.
- The Node runner has the same gap at HEAD, but narrower.

**Fix:** decide and write the hold under one machine-wide lock, and read tickets and holds again after getting it. The uncommitted work does this with a file, `grant.lock`.

**Comments on that uncommitted fix (read, not compiled or run)**
- The design is right. Windows frees the lock when its process dies, both runners take the same file, and both read again after taking it.
- **Both halves must be published together.** A Node runner from an older published copy does not take the lock, so the race stays open against builds started from one.
- In Rust, any open error except a sharing violation goes up through `?` and ends the build with 126. A short "access denied" from a virus scanner would do that. Treat it as "not my turn".
- In Node, `openTurn` throws on any code except `EBUSY`. In `build-run.mjs` it is called inside `setInterval`, where a throw would end the runner while its cargo goes on. Catch it there.
- The lock covers the whole machine and is held across a full look at the queue. A suspended holder stops every folder's grants until it resumes. Builds still give up at their own limit, so this is bounded.
- The leader now waits up to 1 s for more members with the sources closed. That is acceptable.
- In the working tree `run.rs` can open a round after the sources were aligned. The files only its members compile are then not aligned. Low risk; align again or note it.
- `grant.lock` does not close findings 2 to 4.

### 2. A verbose cargo opens the sources while it still compiles
**Where:** `kit-build\src\output_watch.rs:12-13`, `kit-build\src\carry_out.rs:103-116`, `kit-build\src\share.rs:17`

**Sequence, `cargo run -v` (or `CARGO_TERM_VERBOSE`)**
1. Cargo prints ``Running `rustc ...` `` for its first compiler call.
2. That matches `PROGRAM_STARTED`, so `on_said` passes the round on and releases the hold at the start of the compile.
3. Edits are let into files being compiled, and the next build starts in the same folder.

**Sequence, `cargo test -v`**
1. In verbose mode cargo prints test starts in backticks too, so `TEST_STARTED` never matches.
2. The leader never passes the turn. `passUntil` is only set at the first pass, so the 90 s cap does not apply.
3. The round and every source in it stay closed for the whole test run. Waiting edits are refused after 240 s and queued builds give up at 280 s.

**How sure:** high. The matching is plain in the code. Cargo's verbose format is from knowledge, not run. The Node runner uses the same patterns, but rounds make the harm larger, and `-v`, `-vv` and `--verbose` are explicitly allowed to share.

**Fix:** accept a `Running` line only after cargo's `Finished` line. Or treat verbose like quiet: no sharing and no early release. Test with recorded `-v` output of `run` and `test`.

### 3. An edit's mark can expire before the edit lands, so the file is written during a compile
**Where:** `hook-holder-beat\src\lib.rs:147` and `279`, `kit-broker\src\slots\admitted_edit.rs:21-29`

**Sequence**
1. The gate lets an edit through and marks it for 15 s, counted from when the hook event began (`call.clock.now_ms`), not from when the mark is written.
2. Other hooks, a loaded machine or a permission prompt take the rest of the 15 s.
3. A build takes its hold, sees no live mark, and starts cargo.
4. The edit lands in a file being compiled.

**Harm:** this breaks the ruling that no file is written while a build runs (KIT-D240). The agent can get a result for half-old, half-new source.

**How sure:** the code path is certain. How often it takes over 15 s is not measured. The kit's own `IN_FLIGHT_S` (`write_window.rs:23`) allows 240 s for the same stretch.

**Fix**
- Stamp the mark with the current time.
- Keep it until PostToolUse or PostToolUseFailure. Both already remove it (`hook-tool-write-record\src\lib.rs:59-63` and `83-85`).
- Use a much longer lapse as the fallback only.
- Log any landing that finds no mark, so the rate is known.

### 4. A broken crate makes a mixed round compile the same failure twice per build
**Where:** `kit-build\src\carry_out.rs` `compile_round` (HEAD ~166-189; working tree now ~190-215), `kit-build\src\share.rs:110-113`

**Sequence**
1. The library does not compile. Agents A, B and C queue with different targets.
2. A leads, and its shared compile fails.
3. A ends the round and compiles the same failure again by itself, to report it.
4. B becomes leader with C still queued and does the same, and so on.

**Harm:** no wrong result, but each leader pays two failing compiles. The plan's own figures are a 47 s median failing compile and 71 compile failures in 247 runs. Waits roughly double exactly when several agents are blocked.

**How sure:** high, by reading. The Node runner limits this by marking queued builds as served once and by using `--keep-going`. The Rust one has neither.

**Fix**
- Remember members whose shared compile failed and do not share with them again.
- Add `--keep-going` to shared `build` and `check` calls.
- If the failure is in the leader's own library, show the captured output instead of compiling again.

This one costs time and does not corrupt anything. If you accept the slower failures, it could follow the switch.

---

## B. Should be fixed, but need not hold the switch

### 5. Killing only the runner leaves cargo compiling with no hold
**Where:** `kit-build\src\child.rs:22-52`, `kit-base\src\runner\job.rs:25-47`

- **Sequence:** `kit-build` alone is killed. Its hold now names a dead process, so every reader deletes it. Cargo goes on. Edits and the next build enter the folder.
- **Harm:** files are written during a compile. Cargo's lock still stops a double compile.
- **How sure:** high. The job object has no kill-on-close limit, and its comment says "Closing its handle ends nothing". A kill of the whole tree is safe. How often only the runner dies is not known.
- **Fix:** hold cargo in a kill-on-close job during the compile. Release it when the tests or the program start, if those may outlive the runner.

### 6. A reused process id keeps a dead build's hold alive
**Where:** `kit-broker\src\lock.rs:13-31`, `kit-broker\src\slots\build_slot_store.rs:17-26`

- **Sequence:** a build crashes. Before anyone reads its hold, Windows gives its id to a long-lived program. The hold then counts as live.
- **Harm:** that folder's builds and edits are blocked until the unrelated program ends. Edits are refused after 240 s each and builds give up, with no recovery of their own.
- **How sure:** certain in the code, rare in practice. Node has the same rule.
- **Fix:** record the process creation time and compare it. `kit-base\src\process_table\windows.rs` already reads it.

### 7. A live hold can be deleted after one failed read
**Where:** `kit-broker\src\slots\build_slot_store.rs:63-81`

- **Sequence:** a read of a hold fails for a moment, for example on a sharing violation. If the file was last written over 10 s ago, it is deleted. A round record is not rewritten during its whole compile, so it is always past that age. Nothing writes a missing hold back.
- **Second form:** a reader sees a dead process, and the record is rewritten for the next member before the reader deletes it.
- **Harm:** the folder and its sources open in the middle of a compile.
- **How sure:** the path is certain, the probability is low.
- **Fix:** delete only a record that was read and names a dead process. Treat any read error except "not found" as unreadable. Read again just before deleting.

### 8. An error while opening a round leaves its record behind
**Where:** `kit-build\src\round.rs` `Round::open` (HEAD ~172-207; working tree 197-237), `kit-build\src\run.rs:193`

- **Sequence:** the record is written, then the next `look()?` fails. `.ok()` drops the error and the build goes on without a round. The record stays, claimed by a live process, with no `passUntil`.
- **Harm:** the sources and the folder stay closed until that process ends, its whole test run included.
- **How sure:** the path is certain, the probability is low.
- **Fix:** delete the record on every error exit, for example by creating the `Round` guard before the first write.

### 9. Members are passed over because the leader still holds its cores
**Where:** `kit-build\src\round.rs` `CLAIM_MS`, `kit-build\src\phase.rs`, `kit-build\src\carry_out.rs:103-116`

- **Sequence:** the leader's tests start and the turn passes. The leader's core charge only shrinks after a settle time plus a 5 s poll, about 10 s. An unclaimed turn also ends after 10 s. If the budget is tight (a running game takes 6 cores), the member cannot be granted in time and is skipped.
- **Harm:** sources stay closed about 10 s per skipped member, and each then queues for its own turn. The gain from sharing is lost.
- **How sure:** medium. The times are from the code; the effect was not measured.
- **Fix:** shrink the charge as soon as the tests start, or do not count time in which no cores were free.

### 10. Ctrl-C during the shared compile does not stop the command
**Where:** `kit-build\src\child.rs:59-77`, `kit-build\src\carry_out.rs` `compile_round`

- **Sequence:** the interrupt handler keeps the runner alive and cargo dies. The runner reads that as a failed compile, prints that each build compiles alone, and starts cargo again.
- **Harm:** the build cannot be stopped with one Ctrl-C. Node stops with 126.
- **How sure:** high, by reading.
- **Fix:** let the handler record the interrupt, and stop after the shared compile if it is set.

### 11. A member does not check that it really got its turn
**Where:** `kit-build\src\round.rs` `claim` (HEAD ~210-231), `kit-build\src\run.rs:205-208`

- **Sequence:** the round is ended or passed on between the member's look and its claim. `claim` finds no record of its own but still returns a `Round`. The member then skips the wait for admitted edits and the source alignment.
- **Harm:** an edit can land in its compile.
- **How sure:** the path is certain and the window is milliseconds. The uncommitted `grant.lock` closes it against `tidy`. It does not close it if the record vanishes another way, as in finding 7.
- **Fix:** if the claim finds no own record, take the normal path.

### 12. A plain `cargo test` shares although it has doc tests
**Where:** `kit-build\src\share.rs:44-96`, `kit-build\src\carry_out.rs:112`

- **Sequence:** `cargo test` with no target flag joins a round. When its tests start, the sources open. Later cargo prints `Doc-tests`, and the hold goes back to compiling without waiting for admitted edits.
- **Harm:** an edit let in between can land while the doc tests compile. The member whose turn it is gets blocked and skipped. The comment at `share.rs:44` says doc tests do not share, which is only true for `--doc`.
- **How sure:** high for the path. Node shares part of it.
- **Fix:** do not share a `test` call without target flags when the package has a library. When `Doc-tests` appears, wait for marks before counting the sources as closed.

### 13. A secret can still reach a hold record and the build log
**Where:** `D:\dev\claude-kit\scripts\broker\build-run.mjs:151`, `hook-holder-beat\src\wait_log.rs:37-40`, `kit-build\src\command_text.rs:11-13` and `47-60`

- **Path 1:** a Node build, or one handed over to Node, writes its raw command as the hold's label. When an edit waits for that build, `build_of` copies the label into the build log unmasked.
- **Path 2:** the Rust masking works by argument name. A positional secret, or a flag such as `--pat`, `--bearer` or `--cookie`, stays visible.
- **How sure:** certain that the text is copied. Whether these projects ever pass a secret this way was not checked.
- **Fix:** mask in `build_of`, use the same masking in Node's label, drop everything after `--`, and mask known token prefixes.
- I found no path by which program output reaches the log.

### 14. A Node build in the same folder ignores rounds and admitted edits
**Where:** `kit-build\src\run.rs:138-147` and the hand-over in `entry.rs`; Node side `build-slot.mjs`

- Node still carries out clippy, doc, bench, install, nextest, ndk and clean, plus every build while the drive is under its floor.
- **Sequence 1:** a Node build starts between a leader's pass and a member's claim, so the member is blocked and skipped.
- **Sequence 2:** an edit is let through just before a Node build takes its hold. Node does not read the marks, so the edit lands in its compile.
- **How sure:** high, by reading. Cargo's own lock still prevents a double compile. Builds running at the moment of the switch behave the same.
- **Fix:** make Node wait for live marks and treat a round's `folder` as a taken folder. Otherwise write this down as an accepted limit.

---

## C. Minor

- **Missing end lines.** A queue error returns 126 with a start line but no end line (`run.rs:166-169`). A killed build never gets one either. KIT-D241 wants everything logged; a later reader could close such records.
- **Record version.** The round's `"v": 1` is written but never checked, so a later kit version could misread an older record.
- **Silent start.** The leader prints nothing when a shared compile starts. Node prints a `[build-merge]` line, so an agent now sees an unexplained pause.
- **Lost last lines.** After cargo ends, its last error lines are awaited for 1 s only (`LAST_LINES`). A slow reader could lose the end of the output.
- **Priority.** `cargo run` without the copy runner is never lowered in priority; Node lowers it.
- **Alignment.** Its git calls have no time limit while sources are closed. Same in Node.
- **Queue read errors.** One passing file error in `look()` ends a queued build with 126. Retry a few times first.
- **Waiting cost.** Every 500 ms each waiting build scans the edit windows about twice per ticket, so total work grows with the square of the queue. Not measured; probably small for five agents.
- **Sharing.** `CARGO_LOG`, which `builds --run` sets, is part of the share key. A direct call and a `--run` call therefore never share.

---

## D. Read and found sound

- **No deadlock between an edit and a build.** An edit writes its mark, then reads holds. A build writes its hold, then reads marks. One always sees the other, and a waiting edit drops its mark first.
- **Waits have limits.** Edits stop at 240 s and queued builds at 280 s by default. A round's passing stops at 90 s, except in findings 2 and 8. A stopped turn ends its edit wait.
- **No build is lost** between its ticket and its hold: tickets are read before holds.
- **Each agent gets its own result.** Every member runs its own command, so output and exit code are its own. A build that asked after the round began is not a member.
- **A crashed member does not block the round.** A dead one is dropped, and the last member or the 90 s limit ends it.
- **Records are replaced atomically**, so a reader does not see half of one.
- **Same as Node by reading:** exit codes 64, 75, 126 and 127, the environment, thread limits, the nested-build mark, the copy runner and the write ledger.
- **Spaces and quotes** in arguments are safe: they go through as a list, with no shell.
- **No program is started in the wait loop.** The three finished log records also show `programs_started_waiting: 0`. CPU use was not measured.
- **Environment values** enter the share key only as a hash.
- **Failed edits** remove their mark. An edit refused by a later check lets its mark lapse.
- **The process cleaner never ends `kit-build`** or a tree that holds it (`hook-session-rules\src\process_tree.rs:91`). It will therefore not clear a hung runner either.
- **`build-folder-queue.mjs`** only handles `cmake --build`, so it does not get in the way of rounds.

## E. Not read, or read but not run

- **Not read:** the per-commit diffs; `slots\collapse_repeats.rs`, `finished_ack.rs`, `git.rs`, `iso_time.rs`; `builds\receipt.rs`; the kit-broker unit tests; `hooks\service-module\client.js`; the hook service's server and resident code; `scripts\publish-programs.mjs`.
- **Only partly seen:** `kit-build\tests\build_log.rs` and the hook-holder-beat tests, because the output was cut.
- **Not run:** every test, including the new ones in `kit-build\tests\grant.rs`.
- **Unexplained:** the third build in the log (`001798434141155-26904-r0`) ended with exit 101 while running its test. I did not check whether that failure was intended.

## Suggested order
1. Finish and publish the `grant.lock` work in both runners together. Then repeat the three-agent check and confirm that at most one hold stands per folder and that a round forms.
2. Fix findings 2 and 3, each with its own test.
3. Fix finding 4, or accept it knowingly.
4. Switch on, then take findings 5 to 14.

Blocks hit: one-file-search (process failure): a shell call cut an excerpt of process_tree.rs with head; nothing in it ran, and I read the files whole in later calls instead

<!-- One note per file (atomic — KIT-D009). IDs KIT-N### (e.g. KIT-N001). Allocate with
     next-id.mjs (KIT-T009). Observations the router classifies as `notes` land here. -->
