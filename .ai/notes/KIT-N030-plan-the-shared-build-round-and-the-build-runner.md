---
id: KIT-N030
title: Plan: the shared build round and the build runner in Rust (KIT-T2506 slice 2)
created: 2026-12-28T03:40:31.814Z
links: []
---

# Plan: slice 2 of KIT-T2506, the shared build round and the build runner in Rust

Marks used on claims: **[read]** = read in source, ruling or ticket. **[measured]** = counted from logs on this machine. **[simulated]** = output of a model I wrote. **[assumed]** = my judgement. **[experiment]** = needs a run by the writer. Paths without a drive are under `D:\dev\claude-kit`. I edited, built and ran nothing of the kit.

---

## 0. The answer first

**A round is a freeze of the sources, not mainly a merged compile.**
- Take all waiting builds of one kind in one folder together.
- Compile once.
- Keep the sources closed until the last of them has passed cargo's "nothing to compile" check. Then let the waiting edits in, then start the next round.

**Why the present merge does not do this**
1. The sources open too early. A hold frees its files when the first test program starts: `scripts/broker/build-run.mjs:212` sets phase `running`, and `rust/crates/kit-broker/src/slots/build_write_hold.rs:77-79` then says "compiles nothing". Waiting edits land, and the next queued build of the same kind compiles the crate again. **[read]**
2. Library test runs are excluded: a command with no `--test` or `--example` name is null (`scripts/broker/merge-queued.mjs:75-77`). **[read]** They are the largest group: 101 of 247 runs were plain `cargo test --lib`, and 70 of those recompiled the game crate. **[measured]** They need no merged compile, because cargo already reuses the program (six queued runs, one compile, 0.03 to 0.10 s each; KIT-T2463 Notes). **[read]** They need the freeze.
3. Of 40.8 request-hours spent waiting in MarbleQuest, 30.9 h passed while another build of the checkout compiled. 5.8 h passed with nothing compiling, for builds that named an edit they waited for. 4.1 h passed with nothing compiling and no edit named. **[measured]**

**Where it lives:** in the runner, with files in the build slot folder. Not in the hook service, and not in a new resident program.

**Order of landing**
1. The freeze plus the build log line, in the existing Node runner. It is small, gives the most relief, and its record format is reused by the Rust runner.
2. Edits and rounds take turns.
3. Edit wait of 240 s, and stopped turns seen.
4. The Rust runner behind a switch. This ends the program starts.
5. A shared failure result.
6. What an agent is told while a build runs.
7. The remaining `builds` commands in Rust, and removal of the Node files.

---

## 1. Measurements

Source: 254 run records in `D:\dev\MarbleQuest\target\broker\runs`, 2026-12-26 05:18Z to 2026-12-28 01:29Z. 247 are finished cargo runs, from 9 writers. All **[measured]** unless marked.

| What | Value |
|---|---|
| Finished cargo runs: `test --lib` / `build --example` / `test --test` / `test --lib --test` / `check` | 101 / 69 / 29 / 14 / 14; the rest are small |
| Of those, runs that recompiled the game crate | lib 70 of 101, example 41 of 69, test file 26 of 29 |
| Queue wait, median / p90 / max | 338 / 1505 / 1834 s |
| Same, after 19Z on 12-27 (the "only earlier edits hold a build" change is live) | 513 / 1641 / 1834 s; 25 of 139 gave up |
| Total queue wait against total compile time | 41 h against 5.3 h |
| Compile when something recompiled, median / p90 | lib 72 / 236 s, test or example 78 / 487 s, check 52 / 157 s |
| A cargo call with nothing to compile, median / p90 (n 41) | 1.9 / 5.4 s |
| A compile that fails, median / p90 (n 73) | 47 / 98 s |
| Compile failures with a readable first error | 38; 18 repeat an error seen under 15 min before, 12 of those met by another agent |
| Builds waiting when one starts | median 2, p90 8 (after 19Z: median 4, max 12) |
| Of those, same kind and same package | median 0, p75 2, p90 3; at least one in 45% of starts |
| Folder idle between two builds although the next had already asked | median 25, p75 94, p90 190 s (n 92) |
| Outputs that say "holding the start: another writer has an edit" | 148 of 247 |
| Run ends | 93 exit 0, 125 exit 101 (71 "could not compile"), 28 gave up in the queue, 5 hit the time limit |

- **Grouping is sound.** Of the 247 runs, 243 name package `marblequest` from the same folder: 113 library tests, 102 test files or examples, 28 checks.
- **Edits** (MarbleQuest transcripts, 72 h, 20 agents and sessions, 2579 landed `.rs`/`.toml` edits): inside a batch, the time from one landing to the next send is median 14 s, p75 42 s, p90 76 s. 39% are within 10 s and 60% within 20 s. A batch lasts median 27 s, p90 173 s.
- **Simulation** of the same requests after 19Z, ask to program ready: one build at a time 1084 s median, one mixed round 281 s, one round per kind 196 s. **[simulated]** The model is not calibrated: its one-at-a-time case is about twice what was observed (491 s). Read only the ranking from it: a round per kind beats one mixed round, and both beat turns. It ignores edits.
- **Against your figures:** yours are 251 runs over 48 h, ask to *finished*, median 453 s. Mine are 247 runs over my window, ask to *program ready*, median 360 s. They measure different ends, so both can hold.
- **The edit log has no line yet.** `C:\Users\Chris Sparks\.claude\claude-kit-state\build-log` does not exist, although runtime 2731b364 is current. I do not know whether no edit has had to wait since, or whether the running sessions use an older service. **Check this first: a silent log is the failure Chris named.**

---

## 2. Point 1: what a round is

**Key.** Two requests belong to one round when all of these match: working folder, target folder, package set, features, profile, `--target`, shaping environment variables, and kind. `mergeRequest` already hashes everything but the kind split (`merge-queued.mjs:81-88`). **[read]** The kinds:
- `lib`: `cargo test --lib`, with or without test files
- `targets`: named test files and examples
- `check`
- `alone`: everything else (bins, `--workspace`, benches, unknown flags), a round of one

**Life**
1. **Open.** The first request whose folder has no round writes its ticket, as today. No extra file opens a round; tickets with one key *are* the open round. Joining is queueing with the same key.
2. **Doors close.** When the folder is free and the front ticket may start, its runner becomes the leader. Members are fixed here: every live ticket with its key that is not held back by an earlier edit. `build-run.mjs:125-126` makes this selection now. **[read]** A request that arrives later goes to the next round.
3. **Compile.** One call, or for `lib` alone the leader's own command.
4. **Pass.** Each member runs its own command exactly as written, one after another through the short freshness check. Test programs run side by side.
5. **Doors open.** Edits that waited land first (step 2 of the landing order), then the next round closes.

**Quiet gap and cap (landing 2).** Between two rounds the doors stay open until no edit has landed for 10 s, at most 30 s in all. When no edit waits and none landed in the last 10 s, the gap is zero. This is Chris's "debounce if there were some last minute changes" (KIT-D240). It amends KIT-D236, so it is his decision (section 12).
- Why not longer: 10 s catches 39% of the gaps in a batch and 42 s would catch 75%, but every round would pay it. KIT-D236 was made because builds once waited up to 630 s.
- What the short gap misses, a half-made batch, is caught by the failure rule in point 3.

**Neither side starves**
- *Edits:* an edit waits for at most one round. Today a waiting edit yields to every build that asked before it (`is_queued_ahead`, `build_write_hold.rs:116-127`), so with 4 builds waiting it can be passed over until its time runs out. **[read]**
- *Builds:* the open turn is at most 30 s, and edits sent while the doors are closing wait like the others.
- *Series:* order between kinds is checks first (the present rule, at most 15 min of precedence, `slot-order.mjs`), then the oldest first request. A kind served twice in a row yields to a waiting other kind **[assumed]**. For several packages in one folder: the package with fewer workspace dependencies first, so a dependency's error shows before its users compile.

**Projects never wait on each other's files:** the key and the freeze name one target folder and one source scope. Only the machine's core budget is shared, as KIT-D135 rules.

---

## 3. Point 2: one compile for different requests

Read in cargo 1.97.0 source. MarbleQuest uses 1.97.1, whose tag gave a 404 in the cargo repo; I assume it is identical here.

| Fact | Mark |
|---|---|
| Cargo locks `<target>/<profile>` exclusively for the whole compile (`src/cargo/core/compiler/layout.rs`). Two cargo calls in one folder and profile never compile side by side. | read |
| `test` and `dev` profiles count as equal when their settings match: the name is left out of the comparison (`core/profiles.rs:739-757`). So `cargo build --test X` prepares `cargo test --test X`, unless a manifest sets `[profile.test]`. `merge-queued.mjs:48` checks for that. | read |
| `cargo test` always needs dev-dependencies. `cargo build` needs them only with named or all examples, tests or benches (`ops/cargo_compile/compile_filter.rs:218-234`), and this feeds feature selection for the whole call (`ops/cargo_compile/mod.rs:286-326`). So plain `cargo build` or `cargo run --bin` may give other features, and must not join a round with tests. | read |
| Features and profile are hashed into each output's name (`compilation_files.rs:750-758`). Another feature set is another compile and never overwrites the first. | read |
| `cargo test --no-run --example X` builds the example as a *test* program, so a later `cargo build --example X` compiles again. | read (experiment in KIT-T2463) |
| `cargo test` refuses `--keep-going`; `cargo build` accepts it. | read (same) |
| `cargo test --test X` also builds the library in its plain form. `--lib` builds it in its test form. These are two compiles of one source. | read in the docs |
| `cargo check` output is separate from build output. | read (KIT-T2302, KIT-T2463) |

**One call per kind**
- `lib`: `cargo test --no-run --lib [--test a --test b]`. If all members ask only `--lib`, no extra call: the leader's own command is the compile.
- `targets`: `cargo build --keep-going --test a --example b …`, as today.
- `check`: `cargo check --keep-going …`.

**These become a series:** different features, profile, `--target`, toolchain, shaping environment, package set or kind.

**The number of targets in one call** is 4 other builds now (`merge-queued.mjs:26`). Keep 4 at first. The log line shows whether raising it helps; no figure supports another number yet.

**Rejected: one call for everything.** The library test program and plain examples cannot come from one call (table, row 5), and the simulation ranks a mixed round lower.

**Experiments for the writer (each in a small fixture crate, except 2)**
1. `cargo test --no-run --lib --test a`, then `cargo test --lib f` and `cargo test --test a`: both must compile nothing.
2. The same in MarbleQuest, with the machine quiet.
3. A compile with `--message-format=json`, then the plain command: must compile nothing.
4. The folder lock is free once `Running` is printed. The kit already relies on this (`build-wait-reason.mjs:4-5`); I did not read the release point in cargo.

---

## 4. Point 3: results, and a half-made change that breaks the build

**Own result.** Every member still runs its own command, so output, exit code and test filter are its own by construction. In 116 of the 247 commands' flag uses `--message-format` appears, and callers parse it, so nothing may rewrite the output. **[measured]**

**Failure, landing 1.** If the leader's compile fails, the freeze ends at once. The members keep their place in the queue, and the known-break rule (KIT-D238) works as now. Without this rule the freeze would hold the crate closed for one failing 47 s compile after another.

**Failure, landing 5**
1. The shared call runs with JSON messages, so the runner knows which target failed. The messages name the target, and `compiler-artifact` names each finished one.
2. Members whose targets compiled run normally.
3. A member whose target, or whose library, failed is not compiled again. It gets the compiler's text as cargo would print it, exit code 101, and one extra line on stderr: which file and line, who last wrote that file, and that this result came from the shared compile.
4. **Who is told:** every member, as above. The last writer of the file also gets the culprit notice at its next tool call. `rust/crates/hook-broken-crate-notice/src/lib.rs:46-65` delivers it today, but only after a kit crate check marks the crate (`hook-file-rules/src/broken_crates/attribute.rs:96`). The round writes that mark itself.
5. **Whose turn is next:** the writer waiting to edit exactly the failing file, once per break, at most 90 s (KIT-D238). Then other waiting edits. Then the next round.
6. A member that did not write the failing file may be tried once more by itself in the next round after the fix, instead of returning a failure that is not its own (decision 5).

**Honest limit:** a member can still get a failure caused by someone else's half-made batch. The round makes that visible and cheap. It cannot prevent it while all writers share one source tree (KIT-D039).

---

## 5. Point 4: where the coordinator lives

**In the runner, with files.** The leader is one of the members' own runner processes. State lives in `~/.claude/claude-kit-build-slots`, where tickets and holds already are.

**The freeze record.** One hold file `slot-<ticket>-round`:
- `round` (id), `writer: "round|<id>"`, `scope`, `targets` (union of the members'), `phase: "compiling"`, `members: [ticket names]`, `pid`, `host`, `ts`, `v`
- **`jobs: 1`, never 0:** `Number(h.jobs) || budget` charges a zero as the *whole* budget (`build-grant.mjs:23`, `build-slot-store.mjs:91`). **[read]**
- **No `targetDir`:** `lockHolder` ignores a hold without one (`build-wait-reason.mjs:24-27`), so members are not blocked by their own round. **[read]**
- The writer name differs from every real writer, so the present hook already holds everyone's edits, the members' own included (`is_other_writer`, `build_write_hold.rs:109-112`). **[read]**
- Its `pid` is always the member whose turn it is. Each member, once it has passed, rewrites the record with the next live member's pid (atomic: `rewriteHold`, `build-slot-store.mjs:57-65`). The last one deletes it.

**When a member has passed:** for tests, the first `Running` line (`onRunning`, `build-run.mjs:212`). For `run`, when the program starts (`forwardUntilProgram`, line 208). For `build`, `check` and `--no-run`, when cargo exits. **[read]**

**What happens when**

| Event | Result |
|---|---|
| Leader or member crashes | Its pid is dead, so every reader treats the record as gone (`liveHolds` and `live_holds` drop dead pids). Sources open, the remaining members queue as today. Fails open to today's behaviour. |
| Leader killed during the compile | Its cargo ends with it. The next member leads; the compile is lost. 5 of 247 runs hit their limit **[measured]**, so this is accepted. The log field `ended: "killed"` counts it. Only if it proves frequent does the compile move to a process of its own. |
| A member never takes its turn | Skipped 10 s after the turn is handed to it. The whole passing phase is capped at 90 s, unless a member really compiles (its own hold then covers it). **[assumed values]** |
| Kit update in mid-round | Each running process keeps its loaded code. The record carries `v`; a runner that does not know that number ignores membership and queues as a plain ticket. The hook reads only fields that exist today. |
| A build started outside the kit | Landing 4: runner and hook try cargo's own lock file (`<target>/<profile>/.cargo-build-lock` from 1.96, `.cargo-lock` before) without waiting. If it is taken and no hold covers it, edits in the workspace wait and the log says `outside`. **[experiment: try-lock against cargo's lock on Windows]** |
| Node broker daemon in the same folder | Same ticket and hold format, so they queue against each other. Dirt-empire and stiletto-2349 configure it (`.ai/config.yml:224` and `:201`). MarbleQuest, road-generator, gridiron-blitz, pixelvision, humanoid-generator, hustle-or-die and inv4d3rs do not. **[read]** |

**Rejected**
- *Inside the hook service.* It is replaced at every publish. The old one lingers 11 minutes and drains for 150 s, while the longest compile on record is 983 s. Two services would hold two memories of one round, and the compile would be orphaned.
- *A program of its own that always runs.* Another lifetime, update path and failure to watch, with nothing it knows that the files do not.
- *A detached compile process per round.* It protects against a killed leader only, which is rare in the log.
- *One target folder per writer.* 8 to 15 GB and a cold build each, and closed sources more of the time (estimated in KIT-T2302).

---

## 6. Known gaps of slice 1, and holes I found

| Gap | Answer |
|---|---|
| A queued build kept from starting for more than 5 s can start on top of an edit let through (`HANDOVER`, `hold_wait.rs:23,135`) | Landing 2. The start check must also wait for an edit *already admitted and not yet landed*, whenever it began. Today `blockingWindows` skips edits begun after the build asked. The wait is seconds, capped at 30 s, so it is not the old starvation. Build: write hold, then read windows. Edit: write window, then read holds. One always sees the other. |
| An edit between two builds passes although a queued build is due | Landing 1 closes it inside a round. Landing 2 closes it between rounds: "doors closing" is a state the hook reads on the *first* look, not only after a wait (`Edit::judge`, `hook-holder-beat/src/lib.rs:149-159`, never asks `is_queued_ahead`). |
| A turn stopped during a wait is logged as landed and claims the file | Landing 3. `client.js:212-217` only rejects locally. It should send `/cancel/<tool_use_id>`; the service (`server.rs:86-103` admits only `/health` and `/event/`) keeps the id, and `hold_wait.rs` checks it at each 250 ms look. Outcome `stopped`, with no `admit`, so no claim and no window. "Landed" is then confirmed by the PostToolUse record. |
| The 105 s cap | Landing 3, below. |

**What 240 s takes**
- The cap is the 120 s check limit less 15 s for judging (`hold_wait.rs:25,60-65`). That limit, `LONG_LIMIT_MS`, is shared by 12 hooks. It also sets `IN_FLIGHT_S` (`write_window.rs:23`), so raising it would double every edit window and hold builds longer. **Do not raise it.** Instead:
  1. `rust/crates/kit-store/src/hook_limits.rs` and its twin `hooks/lib/hook-limits.mjs`: a limit of its own for the edit check, 255 s (240 + 15).
  2. `resident.rs`: `DRAIN_TIME` from 150 s to 270 s. A replaced service must outlive its waits.
  3. `IN_FLIGHT_S` keeps its present value.
  4. `client.js` allows 300 s per call and 600 s at most, so it needs no change. **[read]**
- 255 s is under the 5 minutes of KIT-D115.
- By your figures a random edit meets the cap in 54% of cases at 105 s and 28% at 240 s. More would break the 5-minute rule. The remainder is refused with the round's expected end, so the agent moves on.
- A 240 s wait during which the agent does nothing works against rule 4. Landing 6 answers that.

**Writes that still pass INTO a running build, against rule 2 (KIT-D240). All [read].**
- (a) The rest of a batch whose first edit landed before the build: `continues_landed_batch`, `lib.rs:248`, `batch_continue.rs:27-49`, for 120 s.
- (b) The writer who broke the crate: `repairs_own_broken_crate`, `lib.rs:238-240`, checked before the hold.
- (c) The build's own writer, and a session's build against its own agents: `build_write_hold.rs:104-112`.
- (d) Shell writes: the guard sees Write and Edit only. `git checkout`, `git pull`, `cargo fmt`, `land-patch`, `move-lines` and `restore-tree` pass.
- In a round, (c) is closed by the record's writer name in landing 1. (a) and (b) are closed for all holds in landing 2, where a writer who must finish or repair gets the turn *between* rounds instead. (d) is decision 3. My proposal there: the kit's own commands and `git checkout/pull/stash/merge/rebase` and `cargo fmt` wait like an edit. Other scripts are accepted as a gap, because KIT-D219 rules that a shell command is not read to find what it writes; they are logged after the fact.

---

## 7. Point 5: the Rust runner

**Program:** `kit-build`, new crate `rust/crates/kit-build`, published by the program map in `scripts/publish-programs.mjs:14` into `<runtime>/<sha>/bin`. Shims `bin/build-shims/{cargo,cargo-nextest,cargo-ndk}` and their `.cmd` start it instead of `node build-run.mjs`.

**It replaces, for builds typed by an agent**

| Node file under `scripts/broker/` (lines) | Rust state |
|---|---|
| build-run (264), merge-queued (141), queue-timeout (48), run-waiting (41) | new |
| build-slot (126), build-backfill (24), build-grant (40), slot-order (46), slot-priority (17), build-wait-reason (50), build-window-gate (35), fix-turn (67), build-width (52), build-origin (18), long-hold-notice (53) | new; only the readers exist |
| build-slot-store (103), write-window (146), build-budget (66), cargo-scope-dirs (175), cargo-metadata-read (67), cargo-targets (60), cargo-build-kinds (37), shim-path (53) | already in `kit-broker`; the store needs its writing half |
| build-probes (69), build-contention (105), build-phase (118), children (66) | new, with Windows calls instead of programs |
| test-run-phase (37), test-exe-copy (114), content-align (142), extract-align (92), manifest-config (72), target-owner (58), clean-guard (121), build-classify, build-env, jobs-flags, cargo-config-jobs, the storage gate | new |
| detached-run (343), run-window (33), build-wait (110), build-status (96) | landing 7 |

**The Node files that must stay for the broker daemon:** `build-slot.mjs` and what it imports, called from `run.mjs:89`, `run-cancellable.mjs:73`, `prepush.mjs:49` and `build-guard.mjs`. That leaves two implementations of one queue, which the contract forbids for good. Landing 7 ends it: `kit-build slot --hold` takes the slot and the daemon calls that program.

**Programs started while waiting now** (you measured 21 PowerShell and 9 tasklist starts per 30 s). All **[read]**:

| Source | Start | Replacement |
|---|---|---|
| `build-probes.mjs:19,37-39` | PowerShell for free memory, every 5 s per waiting build | `GetPerformanceInfo` |
| `build-probes.mjs:55-57` | tasklist, every 5 s | the process snapshot in `rust/crates/hook-service/src/processes.rs`, moved to a shared crate |
| `build-contention.mjs:32-52` | PowerShell for the whole process list, every 5 s per running build | same snapshot plus process times |
| `build-budget.mjs:38-41` | PowerShell for the core count, once, cached | `GetLogicalProcessorInformationEx` |
| `children.mjs:40-43` | taskkill | a Windows job object, which ends the whole tree. **[experiment: with the rustup proxy]** |

Before the wait: one `cargo metadata`, `rustc -vV`, and about a dozen git calls for the source alignment. `cargo metadata` runs once per ticket. It can be kept by the manifest's and lock file's hashes. The git calls run once at the start, not in the wait.

**What stays the same for an agent**
- Commands: `cargo …` through the shim, `builds`, `builds --run "<command>" --out --timeout --tool-timeout`, `--result`, `--wait`.
- Exit codes: cargo's own; 75 gave up in the queue; 64 refused; 126 not started; 127 not found; `builds --result` answers 2 while the run goes on.
- Lines other code reads: `[build-budget] queued for …`, `holding the start …`, the "not built" line, the give-up line.
- Run records: `id, command, cwd, root, out, writer, limitS, why, windowS, status, startedAt, exit, endedAt, waitedS, dirty, recovered`, and `finished.log`.
- Environment: `CLAUDE_KIT_BUILD_WRITER`, `CLAUDE_KIT_BUILD_HELD`, `CLAUDE_KIT_BUILD_MAX_WAIT_S`, `CLAUDE_KIT_SHIM_DEPTH`, `CARGO_BUILD_JOBS`, `CLAUDE_KIT_RUN_QUEUED_FILE`, `CLAUDE_KIT_RUN_WAITING_DIR`.
- Below-normal priority, the test-program copy, and the `cargo clean` guard.

**Code that knows the runner by its command line, to change with it**
- `rust/crates/hook-session-rules/src/process_tree.rs:23`: `BUILD_QUEUE` matches `scripts/broker/` or `target/broker`. A bare `kit-build.exe` does not match, so **the clean-up of orphaned programs could end a waiting build**. Add the name in the same commit.
- Its cases: `process_tree/tests.rs:76`, `hook-agent-roster/tests/roster.rs:154`, `tree-changes/src/leads.rs:334-335`.
- Paths: `hooks/legacy/lib/run-credits.mjs:14`, `kit-broker/src/builds/build_run.rs`, `shim_path_tests.rs:142`, `scripts/build-sweep/shim-gate.mjs`, `linked-launch-guards.test.mjs:17`, `hook-test-exe-in-place-gate/src/lib.rs:26`.

**Tests that launch the runner and must run against both:** `build-run`, `build-run-align`, `build-run-priority`, `merge-queued`, `clean-guard`, `target-owner`, `shim-path` (all `scripts/broker/*.test.mjs`) and `scripts/build-sweep/shim-gate.test.mjs`. Give them one setting, `CLAUDE_KIT_TEST_RUNNER=node|rust`. That is the parity proof, with no second set of tests.

**Failure of the program:** if `kit-build` is missing, the shim falls back to Node and logs `runner: "node", why: "program missing"`. A silent fallback would hide the fault.

---

## 8. Point 6: what an agent is told while a build runs (landing 6)

- **In the runner's output, at the queue:** "Shared build of marblequest library tests, with 3 other agents. Compiling since 14:02:10, usually 72 s. Your result comes from it. Until then these are open: `docs/`, `*.rhai`, `assets/`, `crates/marblequest-music`, `tests/moat.rs`." Open places come from the hold's scope and `targets`: a test file the build does not read is already free (`test_file_unread`). **[read]** The usual time is the median of the last 20 log lines with that key.
- **In a refused edit:** the same list and the expected end, instead of today's "run `builds --wait`" (still in `hook-file-rules/src/broken_crates/messages.rs`; `build_hold_message`, `build_write_hold.rs:274`, is used only by its test and should go).
- **The result comes to the agent.** At its next tool call after its run ends, it gets one line with exit code and output file. `hook-broken-crate-notice/src/long_hold.rs` already delivers notices this way. An agent that started `builds --run` therefore need not ask or wait.
- **Edits stay a wait, not a queue.** The hook cannot write the file later for the agent. The cap and the list of open places are what let it move on.
- The session-start text is slice 3.

---

## 9. Point 7: the log line

Same file and writer as the edit line: `kit_broker::slots::build_log::append`, `build-log/YYYY-MM-DD.jsonl`, 30 days kept. The Node runner of landing 1 appends the same shape. One `start` line and one `end` line, so a crash still leaves a receipt.

`kind: "build"`, `event`, `id` (round), `v`, `project`, `tree`, `target_dir`, `kit`, `runner` (node or rust), `key`, `class`, `package`, `targets`, `hold` (record name, joins with the edit line's `build.record`), `opened`, `doors_closed`, `gap_ms`, `edits_waited_for` [{writer, file, ms}], `compile_start`, `compile_end`, `doors_opened`, `closed_ms`, `edits_held`, `cores`, `crates_recompiled`, `members` [{session, agent, run, command, asked, waited_ms, wait_by {folder, edit, cores, memory}, compiled_again, passed, ended, exit}], `result` (ok, failed, killed, crashed, gave up, refused), `error` {code, file, line, last_writer}, `outside`, `programs_started`.

- `wait_by` is the field that would have answered this week's question without my scripts.
- `compiled_again` proves or disproves the freeze.
- Commands are stored as typed, cut at 300 characters. Environment values never go in.

**Reading it:** `builds --log <project> [--since 2h] [--failed]` prints edit and build lines in time order, with totals: rounds, members per round, waits by cause, closed time, edits held and refused. I found no such command today. **[read]**

---

## 10. Point 8: the steps

### Landing 1. Sources stay closed until every waiting build of the round has passed; the build log line
- **Files:** new `scripts/broker/build-round.mjs` (record, hand-over, limits), new `scripts/broker/build-log.mjs`. Changed: `build-run.mjs` (members at 125-128, passing at 208-225), `merge-queued.mjs` (accept `--lib`, a key with kind; nothing to merge when all are `--lib`), `slot-order.mjs` (members of the running round go before other tickets of the folder), `build-status.mjs` (show the round, `--log`), `build-budget.mjs` (`round: on|off`).
- **No Rust change is needed for the freeze**, except that `repairs_own_broken_crate` and `continues_landed_batch` (`hook-holder-beat/src/lib.rs:238,248`) must not pass a hold with a `round` field.
- **No ruling is needed:** members are fixed when the round starts, and an edit begun before a member asked still goes first.
- **Tests:** new `scripts/broker/build-round.test.mjs`: `a second library run compiles nothing when an edit was sent in between` (**fails on today's code**), `the round is one core and no folder lock`, `the next member owns the record when the leader exits`, `a dead member opens the sources`, `a failed compile ends the round at once`, `a build that asked later joins the next round`, `a member that asked after a waiting edit is left out`. In `rust/crates/hook-holder-beat/tests/wait.rs`: `a member's own edit waits for its round`, `a continued batch waits for a round`. Rerun `merge-queued`, `slot-order`, `build-run`.
- **Number:** the share of cargo runs that recompile the game crate: 70 of 101 library runs, 41 of 69 example builds. Members after the leader must be near 0. Second: median queue wait, 513 s after 19Z.
- **Turn back:** `"round": "off"` in `~/.claude/claude-kit-build-budget.json`, read at each build. No publish.
- **Risk:** sources stay closed about 2 to 5 s longer per member, so with the present 105 s cap some more edits are refused. Watch `refused at the cap`. If it rises, do landing 3 before landing 2.

### Landing 2. Edits and rounds take turns
- **Files:** `build-window-gate.mjs`, `write-window.mjs`, `build-round.mjs`; Rust `write_window.rs`, `build_write_hold.rs`, `hold_wait.rs`, `hook-holder-beat/src/lib.rs`, `batch_continue.rs`.
- **Change:** the doors-closing state; edits waiting at a round's end go first; gap 10 s, cap 30 s; an admitted edit holds the start until it lands; exemptions (a) and (b) end.
- **Needs:** decisions 1 and 2.
- **Tests:** `write-window.test.mjs`: `an admitted edit holds a start until it lands`, `the open turn ends at its cap while edits keep coming`. `wait.rs`: `an edit sent while the doors close waits`, `an edit that waited through one round lands before the next`, `the breaker's repair lands between rounds, not into one`.
- **Number:** edits held through more than one build (from edit lines), target 0; builds that failed on a file another writer changed within 30 s; folder idle with a build waiting, now median 25 s and p90 190 s, must not rise.
- **Turn back:** `"turns": "off"`.

### Landing 3. Edit wait of 240 s, stopped turns seen
- **Files:** `hook_limits.rs`, `hooks/lib/hook-limits.mjs`, `resident.rs`, `server.rs`, `hooks/service-module/client.js`, `hold_wait.rs`, `wait_log.rs`.
- **Tests:** `wait.rs`: `a stopped turn claims nothing and is logged as stopped`, `the wait ends 15 s before the check's limit`. `hook-service/tests/swap.rs`: `a replaced service keeps a waiting edit to its end`. The limits' parity test. `service-module.test.mjs`: `a stopped call tells the service`.
- **Number:** share of held edits refused at the cap, expected to fall from about 54% to 28% on your figures; `stopped` lines above 0.
- **Turn back:** `CLAUDE_KIT_EDIT_WAIT_S`, or a key in the same config file, read per call.

### Landing 4. The Rust runner, behind a switch
- **4a:** the wait and the readings (queue, grant, order, memory, processes), with `cargo test/build/check/run` through it. Switch `"runner": {"D:/dev/marblequest": "rust"}`, default Node. **4b:** `clean`, nextest, ndk, the storage gate, outside builds. **4c:** default Rust.
- **Tests:** the eight runner tests against both; new `rust/crates/kit-build/tests/interop.rs`: `a Node ticket and a Rust ticket take turns`, `a Rust round holds a Node build of the folder`; `tests/no_starts.rs`: `sixty seconds of waiting start no program`; `process_tree/tests.rs` with `kit-build.exe`.
- **Number:** programs started per 30 s by waiting and running builds, 30 now, target 0. Also the field `programs_started`.
- **Turn back:** `"runner": "node"`. No publish.

### Landing 5. A shared failure is told once
- **Files:** `kit-build/src/{compile,outcome}.rs`, `hook-file-rules/src/broken_crates/attribute.rs`, `fix_turn`.
- **Tests:** `a member of a failed library gets the error and 101 without a compile`, `a member whose target compiled still runs`, `the last writer of the failing file is named and has the next turn once`.
- **Number:** repeated compiles of a known error, now 18 of 38 readable failures, 12 of them met by another agent, at a median of 47 s each.
- **Turn back:** `"shared_failure": "off"`.

### Landing 6. What an agent is told
- **Files:** `kit-build/src/told.rs`, `build_write_hold.rs` messages, `broken_crates/messages.rs`, a notice beside `long_hold.rs`.
- **Tests:** `a queued build names its sharers, its usual time and open places`, `an open place is truly outside the hold`, `a finished run is told once at the next call`.
- **Number:** landed edits per hour while a build compiles; `builds --result` calls per run.
- **Turn back:** `"notices": "off"`.

### Landing 7. The rest in Rust; Node files go
- **Files:** `builds --run/--wait/--result` and the status readout; `kit-build slot --hold` for the daemon; delete the replaced files.
- **Only after** 4c has run for a week with no fallback line in the log.
- **Tests:** the `detached-run*`, `build-wait`, `build-status` tests against both, then removed with their files.
- **Number:** `node` processes alive during a busy hour; the count today is not measured.
- **Turn back:** the previous runtime, 72 h kept.

**Deserves saying aloud:** landing 1 adds about two small Node files that landing 7 deletes. I recommend it all the same. The Rust runner needs some twenty modules before it can run a build, and the relief should not wait for them. The record format and the tests carry over.

---

## 11. Invariants to test and keep

1. No edit lands between a round's compile and its last member's pass. **Fails today.**
2. No build starts while an admitted edit has not landed. **Fails today** (gap 1).
3. No edit is passed over by two rounds. **Fails today.**
4. No open turn exceeds 30 s.
5. A waiting build starts no program. **Fails today.**
6. Output and exit code of a member equal those of the same command run alone.
7. A dead process never keeps sources closed.
8. Two folders share cores only, never a freeze or a turn.
9. Every round has a start line; every ended round has an end line, a killed one included (written by whoever finds it dead).

---

## 12. Decisions that are Chris's

1. **May a build wait briefly for edits that begin after it asked?** Today the answer is no, by KIT-D236. *Recommended: yes, bounded.* Edits that waited go first, then 10 quiet seconds, never more than 30 s. Cost: up to 30 s per round. Without it, waiting edits can be passed over by every queued build. Blocks landing 2 only.
2. **Do the two exceptions that let a writer into a running build end?** They are the rest of a half-landed batch, and the writer repairing its own break. *Recommended: yes.* It follows from "I do not want file writes while there is a build running"; those writers go between builds. Cost: the running build finishes on the half-made state.
3. **Do shell commands that rewrite sources (`git checkout`, `git pull`, `cargo fmt`, the kit's own patch commands) wait for a build as well?** *Recommended: yes for this named list*, after landing 3. Cost: a pull can wait up to 4 minutes. Other scripts stay unguarded.
4. **May one edit wait up to 4 minutes instead of 1 min 45 s?** *Recommended: yes.* Fewer refusals, but the agent stands still for that time.
5. **After someone else's break, does the build runner try an innocent agent's build once more by itself?** *Recommended: yes, once.* Cost: that agent's answer comes one round later, instead of a failure it cannot fix.
6. **Does a build Chris starts by hand, outside the kit, also hold agents' edits?** *Recommended: yes.* Cost: agents wait while he compiles.

Not his, decided here: file format, names, numbers of cores and members, order of kinds, runner before service.

---

## 13. Not verified
- Whether slice 1's edit log works in live sessions: there are no lines yet.
- `.exe` lookup through the shims in Git Bash; the job object with rustup; try-lock on cargo's lock file. All listed as experiments.
- Cargo 1.97.1 against 1.97.0.
- How often shell commands write into a running build. Not counted.
- The 10 s, 30 s and 90 s limits are chosen from the edit gaps above, not tested live.
- The broker daemon in rapid-game's own checkout: not checked.

Blocks hit: registry-guard, name taken from the gate's crate because the block printed no id (process failure): a shell command named the machine registry; I read the file with the Read tool instead

<!-- One note per file (atomic — KIT-D009). IDs KIT-N### (e.g. KIT-N001). Allocate with
     next-id.mjs (KIT-T009). Observations the router classifies as `notes` land here. -->
