# Build broker — a single-checkout patch queue

KIT-T270 built it; KIT-T276 reworked it (design: `docs/design/broker-patch-queue.md`).
ONE Node daemon per checkout is the only writer of the build inputs it owns: it applies queued patches, runs the
pre-write gate, compile-checks the touched packages with the checkout's shared `CARGO_TARGET_DIR`, runs exactly the
test commands a patch's envelope names, and lands green patches on `main` by explicit paths. **It never starts a test
on its own** (KIT-D162, KIT-D163, KIT-T1115): a patch that names no test gets no test; see "Implicit runs" for every
run that starts without a request and the one setting that turns it on. Any number of read-only `patch-worker` agents
read the tree and queue patches; none writes or builds. No worktrees, no lane branches. The daemon costs no
tokens; stuck patches escalate to the orchestrator.

Worker workflow: the `patch-worker` skill. This page is for the OPERATOR.

Any agent can be a worker, Claude or not (Codex, GPT): the whole interface is two shell commands,
`submit.mjs` (the envelope on stdin) and `wait.mjs`, with the envelope format in the skill. An agent
that edits the tree by hand instead pauses the lane's queue until its edits are committed or reverted
(pre-write names the daemon and the queue length at the first edit); point such an agent at the skill
rather than giving it a second write path.

## The pieces (`scripts/broker/`)

- `broker.mjs` — the daemon; also `pause` / `resume`, and `clean <path...> | --pycache` (removes untracked
  leftovers such as a stray `__pycache__`; tracked files are refused, a patch deletes those).
- `submit.mjs` — a worker pipes a patch envelope on stdin; prints the job id. It never waits. Before queueing, the pre-write gate runs on the patch and (with `broker.precheck`, default on) `precheck.mjs` runs a compile check, never a test, in the broker's own `precheck` tree and persistent target dir (`broker.precheck_timeout_s`, default 90): the targets the job's own cargo commands name, then `affected.check` narrowed to the crates the patch touches; a patch touching no crate is not prechecked (said on stderr). A gate failure or a rustc error prints the failed result, exit 1, and the job never takes a queue slot; a timeout or any other trouble queues the job as before. `--measure` queues a measurement job (see below). `--agent <id>` names the submitting subagent.
- `wait.mjs` — blocks on a result (default 100 s, under the 120 s a foreground Bash call survives; `--timeout`
  is cut to the Bash call's window minus 10 s: pass `--tool-timeout <s>` equal to the Bash timeout for a longer wait, up to 540 with the Bash timeout
  at 600000; a subagent: at most 300, once; the hook adds both), exits with the status, prints the queue position on timeout (exit 2:
  the job is still running, wait again). A pending job never gets a failing code: a stripped console (EPIPE), SIGTERM/SIGHUP/SIGINT or a throw in the poll loop all end as STILL RUNNING, exit 2 (KIT-T851).
- Subagents (KIT-D115): the broker-agent-tag hook adds `--agent <id>` to their `submit`/`wait` calls and a `--timeout 170` (the harness moves any foreground call to the background at 180 s; `wait.mjs` cuts a longer ask to fit); `wait.mjs` refuses `--timeout` over 300 and `watch.mjs` refuses outright when the caller is a subagent. A subagent waits once, then writes a handoff in the ticket Notes and ends. Every final result appends one line to `target/broker/finished.log` (`<ISO> <job id> <verdict> agent=<id|-> ticket=<id|->`), the orchestrator's one Monitor target for resuming a handed-back agent.
- Waiting on a running build (KIT-D240): the write guard (`rust/crates/hook-holder-beat`) holds an edit of a file any running cargo build compiles, the writer's own build too, lands it when no build compiles the file, and refuses it only after about 240 s: send the edit again. Each wait, refusal and edit let in beside a build of its crate is a line of the build log, and so is each build of the Rust runner; `builds --log [<project>] [--since 2h] [--failed]` reads it back (`rust/crates/kit-build/src/log_reader.rs`). No edit needs a wait of its own. The verb for anything else that has to know when a file is free (KIT-T1142): `builds --wait "<abs file>" --timeout 170 --tool-timeout 180`, one foreground call with a Bash timeout of 180000 (`bin/builds` runs `scripts/broker/build-status.mjs`, which hands `--wait` to `build-wait.mjs`). It returns exit 0 the moment no live build compiles the file (the build ended, or began its test phase; a new build of the same crate keeps it waiting), prints each build it saw with its starter and how long it held, and past the cap (never over 170 s) exits 2 naming the holder: hand off or work on files outside that crate. `builds --wait` is not a broker job, so `broker-wait-gate` leaves it alone.
- The scope of a build hold (KIT-T1147): a hold covers the built packages and their transitive path dependencies, never a workspace sibling outside that closure. `-p NAME` resolves against every package of the dependency graph (a framework crate that is a path dependency, not a member, of the demo workspace is found); `--manifest-path` and `-C` move the metadata read to the workspace they name; metadata that fails for every platform (a wasm-only registry crate not downloaded fails an offline read) is read again with `--filter-platform` for `--target` or the host triple. The hold records `scopeVia` (path to dependency chain) and `scopeReason`; the refusal prints "why this file: it is reached through rg-reflections -> rg-graphics -> rg-engine". A form the parser cannot resolve fails closed (an unknown `-p` name holds every member, unreadable metadata holds the workspace directory) and the refusal prints `scope: wider than the build's dependency closure because <reason>`; report that line.
- Resume (KIT-T822): every submit first writes `target/broker/submissions.jsonl` (job, agent, session, ticket) and a kept copy `submitted/<id>.json` (14 days). The reconciler (`hooks/lib/handback.mjs`) joins those with the roster, `finished.log`, `finished.ack` and the ticket Notes and names one step per ended writer: `RESULT READY: <job> <verdict> for <ticket>, reopen <agent>`, `node scripts/broker/resubmit.mjs <job>` for a lost job, a fresh worker for a lost job with no copy or a dead agent, a successor for a Handoff. orient and the UserPromptSubmit hook print the steps; the Stop gate blocks once and names the step that did not happen. A SendMessage to the agent or `node scripts/broker/ack.mjs <job…|--agent <id>|--all>` acknowledges its jobs.
- The run window for a runner (KIT-T2012, `run-window.mjs`): `builds --run` exports `CLAUDE_KIT_RUN_WINDOW_END` to the command, the end of the call's wait window in whole epoch seconds (the record's start plus the `--timeout` the call names, cut to the tool window; absent when the run names no window). A runner that starts units one after another (a feed or census loop) compares it to the clock before each unit and does not start one whose expected seconds exceed what is left, so the run ends inside the window and the call returns the result instead of "still running"; a node runner calls `unitFits(expectedS)`. The run's kill limit (`CLAUDE_KIT_BUILD_MAX_WAIT_S`) is a separate clock: this one only says when the caller stops waiting.
- The Monitor stream (KIT-T1349): the orchestrator's one Monitor is `tail -n 0 -F target/broker/finished.log | grep --line-buffered -E "<run ids>"`. The retrieval gate (`one-file-search`) lets a `tail` follow (`-f`, `-F`, `--follow`) of a file named `finished.log` feed a grep (`hooks/lib/one-file-search.mjs`, `hooks/query-gate-finished-log.test.mjs`); a follow of any other file, a plain `tail`/`cat` of it, and a grep of it stay blocked, and the block text names this form. The stream carries broker job ids and `builds --run` ids (`run-…`) alike. This Monitor is the orchestrator's; a subagent never follows the log (KIT-T1365): it makes ONE `builds --run` call, ends its turn naming the run id when the run still goes, and is resumed from the run's line. `wait.mjs` waits on broker jobs only; given a run id it reads the run's record once and exits 2 while it runs (KIT-T1366). A `builds --run` is stopped after 1200 s; a run known to be longer (a full suite the maintainer approved) raises it with `--limit <s> --why "<reason>"`, at most 7200 s. The gate and the launcher refuse a raise with no reason; the reason rides on the run record, in `builds --result` and on the run's finished.log line as `limit=<s> why=<reason>` (KIT-T1377).
- Measurement lane (KIT-D115): `submit.mjs --measure --test "<cmd>"` queues a job that prints numbers and may fail by design. It is not in the landing queue (`result.mjs listMeasure`), runs only as idle work in the check tree (`measure.mjs`), is abandoned the moment any lane has a job queued (the job stays queued), ends `measured` with each command's exit and log tail, and never counts as a red run. It never lands.
- Check tree (`check-tree.mjs`): a fresh worktree takes the live tree's file mtimes (`mtime-align.mjs`), so cargo does not recompile the workspace there (a synthetic 30-crate workspace: 43.4 s before, 0.36 s after).
- `watch.mjs` (KIT-T697, `watch-events.mjs`) — blocks on the CHECKOUT, not one id: `--for landing` (next job to land), `--for suite` (next finished full-suite run), `--for any` (default; next finished job or suite run), across every lane. Same timeout, exit codes (0 good, 1 bad, 2 timeout) and `--since <ISO>` replay as the last line it prints. An orchestrator uses it, with `wait.mjs` for a known id, and never tails or greps `target/broker/logs`: `hooks/broker-log-gate.mjs` blocks that (check-id `broker-log`), and `hooks/orphan-reaper.mjs` ends the pipelines a dead shell left behind.
- by concern: `envelope` (parse) · `apply` (in-memory dry run) · `admit` (dirty/plan/gate checks) · `patch` (one job) · `train*` (several jobs, one build) · `gate`
  (pre-write hook) · `land` (path commit, push, pin) · `preimage` (restore journal) ·
  `diagnose` (rustc / test extraction) · `report` · `summary` (orient lines) · `control` ·
  `config` · `git` · `glob` · `run` · `result` · `submodule` · `queue` · `lock`.

## Running it

```
# background Bash from the orchestrator; a second start while one is live exits 1
node <kit>/scripts/broker/broker.mjs --root <checkout> [--idle-exit 30]

node <kit>/scripts/broker/broker.mjs pause  --root <checkout>   # stop starting jobs
node <kit>/scripts/broker/broker.mjs resume --root <checkout>
node <kit>/scripts/broker/broker.mjs --root <checkout> --once   # drain once and exit
```

`--idle-exit <min>` exits after that many idle minutes (empty queue, not paused). The lock
(`target/broker/broker.lock`) is reclaimed when its pid is dead, so a restart is idempotent;
a crash mid-job leaves the job queued and the restart restores the tree first.

Orient lists the daemon state, the patch in flight (`target/broker/inflight.json`) and the
landings since the last look.

## Phases per patch

Stop at the first failure; each writes `target/broker/results/<id>.json`.

1. `submit-dryrun` — `submit.mjs` applies every op in memory to `git show HEAD:<path>`. A miss
   returns `stale` in seconds and never queues (exit 1, no job id); stderr prints each op index, path,
   reason and fix hint (a `create-exists` says to edit the existing file with SEARCH/REPLACE). A
   byte-identical envelope that already came back stale on the same base (`stale-envelopes.json`)
   is refused the same way, phase `submit-repeat`.
2. `apply` — the daemon re-runs the dry run against current `HEAD`. An `edit` applies while its
   SEARCH text matches exactly once, so intervening commits do not matter unless they touched
   that text. Misses are `not-found`, `ambiguous xN`, `create-exists` (a `write` onto an
   existing tracked or untracked path), each with the closest excerpt and
   `git log base..HEAD -- <path>`.
3. `gate` — `hooks/pre-write.mjs` runs per surviving file on a synthesized Write payload
   (file length, comments, magic numbers, forbidden paths). Failure → `gate`, tree untouched.
4. `run` — pre-images go to the object database and `inflight.json`; the files are written;
   the commands run: the compile check of the touched packages (`patch_check`), then the envelope's own `--test` commands and
   nothing else (`-j <jobs>`, `--no-fail-fast` for `cargo test`/`cargo t`; the `t`/`b`/`r`
   aliases compose too). A patch with no command runs the compile check alone; with `patch_check: off` it runs no process at all.
   A check-only patch restores byte for byte afterwards.

   **Failure attribution** (`attribute.mjs`; only with `attribute_failures: true`, default off): a command that fails with named failed tests and
   no rustc error is re-run on the pre-patch tree (the journal restores it; untouched dirty
   files stay as they are), filtered to those tests (nextest `-E "test(=a) or test(=b)"`, else
   libtest `-- --exact a b`), then the patch is re-applied. A test that also fails without the
   patch is foreign: the job passes when every failure is foreign, and `foreign: [{test,
   reason}]` is recorded and printed. A test that passes without the patch fails the job; a
   build error is never attributed.

   **Deferred** (`deferred.mjs`; recorded only under `attribute_failures: true`, re-run only under `recheck_deferred: true`, both default off): each foreign test is also written to
   `target/broker/deferred.json` (test, command, repo, job, reason, dirty paths). While idle the
   daemon re-runs just those tests when HEAD moves or a recorded dirty path turns clean: a pass
   drops the entry; a failure with none of its recorded paths dirty is a real break, filed with
   `cap bug` in the repo and dropped. `broker status` and the orient banner list them.

   **Baseline cache** (`baseline.mjs`): a base run is keyed by the pre-patch tree state, the
   held pins and the command; a repeat (a worker's next red revision on the same HEAD) reuses the
   base log without restoring or rebuilding.

5. `land` — with `--land` and green: `git add` + `git commit -- <paths>` (never `-a`/`-A`),
   message `<title> (implements <ticket>)` with a `Broker-Gate: <job> N/N commands green …`
   body that the ticket evidence floor (KIT-T061) cites, push `main`. `--land` needs `--ticket`.

## Fast landing (KIT-T472)

- **Green cache** (`green.mjs`): a passed check-only run is keyed by HEAD, the tracked edits in
  the tree, the patch's files, its pins and its commands. A `--land` with the same key lands on
  that evidence (`reusedFrom` in the result) without building or testing again.
- **Check gate** (`land_gate: check`, the default since KIT-T1115; `landgate.mjs`): a landing, and a patch that names no command, runs the compile
  check of `patch_check` (default `touched`: `affected.check` narrowed to `-p <crate>` for each package the patch touches, one command per
  workspace, `--features` dropped inside a nested workspace and a `package/feature` kept only when a named package is it or depends on it; `workspace`: the whole `affected.check`; `off`: nothing). A path outside every crate
  adds no check. A landing that compiles nothing says so: `selection.notCompiled` in the result and `no compile check: <why>` in the trailer. Then only the envelope's own commands (suite-shaped ones still leave the gate, listed in
  `selection.dropped`), plus `affected.conformance` when the change maps to the test it names. It maps no other tests, runs no dependents' tests, and never waits on a test it was not asked
  for, so a landing never blocks on tests (KIT-D162). A landing that reuses a green check-only run adds the missing compile checks only.
  The result's `selection.check` names the mode; the `Broker-Gate:` trailer says `compile check (touched), no tests`.
- **Affected gate** (opt-in: `land_gate: affected`; `affected.mjs`, `landgate.mjs`): a landing runs
  `affected.check` (default `cargo check --workspace --all-targets`) narrowed to `-p <crate>` for the crates it touches, one command
  per workspace (a `package/feature` is kept only when a named package is it or depends on it; `patch_check` does not apply), plus `affected.test -p <crate>`
  over the targets its changed paths map to (`tests/x.rs` → `--test x`; a `src` module →
  `--lib` + the tests naming it; a shared test module or asset → the tests naming it;
  `src/bin/b.rs` → `--bin b`). A test binary folded from many files (`tests/<area>/main.rs` with one module per old file) is selected by module: a changed module file runs `--test <area> -- <module>::` plus the modules whose source names it, a src module runs only the modules that name it (the whole binary when its main.rs names it outside its `mod x;` lines), the binary root or a non-module file runs the whole area; filters ride in a command of their own because a filter applies to every binary of a command, plus the worker's targeted commands. Suite-shaped commands (a
  `suite` entry modulo `-j`/`--no-fail-fast`, or an unfiltered `cargo test`) leave the gate. A
  `.rs`/`Cargo.toml`/lock outside every crate adds no check or test of its own (listed in `selection.unmapped`): a change holding
  nothing else runs the job's commands, or `verify_default`, less the suite-shaped ones, so a root manifest is compiled only by a
  command the job names. No crate is checked or tested because it depends on a touched one (KIT-D211). `affected.conformance` joins
  only when the change maps to the test target it names and no other command runs that target. The result carries
  `selection: { reasons, dropped }`, and a gate's list is what runs: an empty one runs nothing, not `verify_default`. A job that carries its own `--test` commands runs those in place of the mapped tests, after the
  check of the touched crates (KIT-T677, also when the landing reuses a green check-only run: the check then runs alone on top of the reused commands; a narrow `--test` list cannot land a break in a target of the crate it does not build; suite-shaped ones still leave); `affected.mandatory: true` runs the mapped set regardless. A crate
  of a nested workspace (a submodule's `rust/`, seen from the superproject or from its lane) is tested
  as `cd <workspace dir> && affected.test -p <crate> …`. `affected.match: module` ties a src module
  to the tests that reach it by path (`parent::mod`, `parent::{…, mod}`, `mod::`) instead of any test
  naming the word (`affected-match.mjs`; dirt-empire HUD patch: 53 specs → 26).
- **Suite cadence, on approval** (`suite.mjs`, KIT-D160, KIT-D161, KIT-T1057): the daemon never starts the full
  suite by itself. Once it is due (`suite_every` landings accumulated, or the first idle moment after `nightly_at`)
  it records `awaiting` in the suite state and prints ONE line (`full suite <sha> is due and deferred: it runs only
  when approved (node broker.mjs approve-suite --root <checkout>)`); `broker status` keeps showing `AWAITING
  APPROVAL`. `broker.mjs approve-suite [--lane <name>]` approves ONE run: while the queue is idle the daemon
  then runs `suite` (default `verify_default`) on the committed HEAD and the approval is consumed. A
  queued job cancels it (it re-runs later, still approved), a hand-edited build path skips it. Dirt Empire 2026-11-11:
  `nightly_at: "02:00"` means the first idle moment after 02:00, so a queue busy all night started the suite at 09:50
  local, held 14 cores for 20+ minutes and starved every other checkout (KIT-T1056). The tree is never
  checked out or rewritten. A red run writes `suite/<sha>.json` and files one `cap regression`
  per failing set: the range since the last green run, the failing tests with their targets,
  and the landings whose paths map to those targets as the inferred causing_commit
  (`suite-blame.mjs`). `broker status` prints the suite line.
- **-j auto** (`jobs.mjs`): every core the RAM feeds at 4 GiB a job, unless a number pins it.
- **Machine build budget** (KIT-D135, supersedes the KIT-T622 slot count; `build-budget.mjs`, `build-grant.mjs`, `build-slot.mjs`, `build-slot-store.mjs`, `build-run.mjs`, `build-status.mjs`, hook `build-wrap`): ONE core budget shared by every Rust build from every project, agent and tool (cargo, rustc via cargo, cargo-nextest, cargo-ndk; C++ is out of scope, add a case in `build-classify.mjs` to extend). Budget = the OS's PHYSICAL cores minus a reserve of at least 2 (`~/.claude/claude-kit-build-budget.json`: `reserveCores` raises it, `gameCores`, `gameProcesses`), 14 on a 16-core box, never sized from logical cores. A build takes cores in arrival order (head of the queue only); a broker command waits for all the `-j` it asks for, a build from a shell (the `cargo` shim, put ahead on PATH by the `build-wrap` hook) starts on whatever is free once 4 cores are. Every `-j`, `CARGO_BUILD_JOBS`, `RUST_TEST_THREADS` and `NEXTEST_TEST_THREADS` is cut to the cores the build holds (a project's `jobs = 24` or `-j 15` is clamped when it runs, never edited), at below-normal CPU priority. Memory: a build waits when free commit-limit memory cannot feed its cores at 4 GiB each (builds younger than 60 s are charged, the first build on an idle machine is never held). A running game (`gameProcesses` image names) takes `gameCores` (6) off the budget and drops builds to idle priority. `cargo run` holds its cores only until the program starts. A running build cannot give cores back, so a hold past 5 minutes (KIT-D104; `LONG_HOLD_MS`, counted from the grant) stretches the budget by one 4-core slice: one waiting build starts on it beside the long holder (memory check still applies; KIT-T1031). No long hold or long queue wait files a kit bug (KIT-D209). A build queued past `CLAUDE_KIT_BUILD_MAX_WAIT_S` (280) exits 75 with a line naming the holder (`held by pid P on N cores for Ns, root <cwd>, job <command>`) and the readout. The hold covers compilation, not the test run (KIT-T1056, `build-phase.mjs`): the holder (the shim, or the broker daemon for its job and post-land suite commands) samples its build's process tree every 5 s; once no compiler (rustc, linker, build script) runs for 10 s and a test process does, the hold shrinks to the tests' measured CPU (rounded up, floor 2 cores) and waiting builds are granted the rest; a compiler that reappears grows it back to the grant at once (the machine may then be over budget until the compile ends). `builds` (`bin/builds`; `--audit` lists project settings over the budget) prints who holds cores and who waits, with a detail line per holder: phase (compiling / running tests), live rustc count, cores charged against live CPU, who started it (`build-origin.mjs`: a session id, or the broker daemon, whose job `broker status` names), the root, minutes held and a mark past 5 minutes. The state is one directory, `~/.claude/claude-kit-build-slots` (`CLAUDE_KIT_BUILD_SLOT_DIR` moves it): every cargo build-shaped broker command and pre-push gate also takes cores there. Not covered: a `cargo` run outside a Claude Bash/PowerShell call (a plain terminal, rust-analyzer's flycheck) and a Codex session. Brokers of different checkouts used to multiply `-j`: a dirt-empire link wave took 167-221 s beside a stiletto build and 10-20 s alone, and a gate hook aborted at a 7 MB heap when the pagefile ran out. A result's command carries `slotWaitMs`. A slot or ticket whose process died is reclaimed.
- **Switches of the Rust runner** (KIT-T2506), in the same `claude-kit-build-budget.json`, read at each build, each one value for every project or one per project folder (`{ "D:/dev/game": "off" }`): `runner` (the Rust runner unless `node`; off Windows and where no Rust program is published, always the Node runner), `round` (on unless `off`: queued builds share one compile and the sources stay closed until each has started) and `quiet` (on unless `off`: a build that waited for an edit starts 15 s after the last such edit landed, so the writer's next edits of that change are compiled with it; edits begun after the build asked neither start nor extend that time, and `builds --log` shows the wait as "the quiet time after an edit").
- **`edits_first`** (KIT-T2529, same file, off unless `on`: it lets an edit begun after a build asked go before it, which KIT-D236 and KIT-D238 do not allow yet): a queued build lets the edits waiting on its crates go first, once, for at most 30 s after their files are free; while a crate does not compile every waiting edit of it goes first, and its queued builds hold until a source or manifest of the crate is written, at most 90 s from the failure. Edits still wait for every running build (KIT-D240).
- **`builds --cancel <run id>`** (KIT-T2529): ends a queued or running `builds --run` of the caller's own session and records it as `cancelled`; another session's run is refused.
- **Suite never holds a landing** (KIT-T504): the suite runs only while the queue is empty and a queued job cancels it within one poll. Commands it finished stay recorded per sha (`state.partial`) and are not re-run while HEAD is unchanged; a landing moves HEAD, so the next run starts over. Under constant load the suite waits; `broker status` shows the last green sha.
- **runner: nextest** (`coalesce.mjs`): a job's or a train's per-target `cargo test`/`cargo t` commands (no `--` filters) run as one `cargo nextest run --no-fail-fast -p a -p b <selectors>` across every package they name: one build, test binaries in parallel. cargo applies a selector to each package that has the target, so a package may run a few extra targets, never fewer; a workspace-wide command keeps its own run. The result entry lists them under `coalesced`.
- **Suite partitions** (`suite-shard.mjs`, KIT-T482): with `suite_partitions: N` each suite run covers one rotating partition (`cargo nextest run … --partition count:k/N`; other suite commands take turns), so a forced run holds the writer for 1/N of the suite.
- **Push gate** (`prepush.mjs`, KIT-T482 item 3): every `git push` and build the broker runs gets the shared `CARGO_TARGET_DIR` and `CARGO_BUILD_JOBS`. A repo entry with `pre_push: true` has the daemon run the repo's own pre-push hook (`git hook run pre-push`) on the landing commit before `git push`; a gate that stamps its green run (rapid-game's rg-gate-green.json) then passes the push at once, so a long gate never outlives git's connection (exit 141). A refused or failed push leaves no local commit: before a rebase the commit is undone and the files restored, after one HEAD returns to the remote tip.
- **Health faults** carry the runtime and daemon pid they happened under; a gate crash is resolved once a later job's gate answers.
- **Batch trains** (KIT-T482 item 1; `train-form.mjs`, `train.mjs`, `train-commands.mjs`, `train-run.mjs`, `train-blame.mjs`, `train-land.mjs`): the head of the queue takes along up to `batch` (default 8; 1 = off) later jobs of its repo that carry operations, hold no `--pin`, pass admission (`admit.mjs`) and touch no path another member, or an earlier skipped job, touches (a Cargo.toml/Cargo.lock edit rides like any file, KIT-T684: its path is claimed, so two jobs over one manifest never share a train, and the Cargo.lock the build rewrites lands in the commit of the member that edited a manifest, else the first). All their files go on the tree under one journal, the union of their commands runs once (owners kept per command; `runner: nextest` merges every package's targets into one run). Green: check-only members pass and are restored, landing members commit by their own paths in submit order and leave in ONE push (`landCommits`); a submodule train pins its superproject once, naming every ticket. Red: foreign tests are attributed against the pre-train tree as for a solo job; the rest is traced to one member (`train-blame.mjs`: a compile error to the member that touched the file; a test to the only member running its command, else selecting its target, else touching its test file or module). Blamed members fail at once with `blame` and the rest rebuild without them; a red nobody can be blamed for splits the group in halves, first half first, each half on the HEAD the earlier one landed. Results carry `train: { id, members, size, builds }`; the landing trailer names the train. A job alone in the queue takes the solo path unchanged. Vetting run on real cargo: `node scripts/broker/acceptance/train.mjs` (serial vs trains, invariants PASS/FAIL; `--crates` for a crate per patch, which also checks one test invocation across the packages).
- **Known red** (KIT-T482 item 5, `known-red.mjs`): a command that fails only on compile errors in files no patch touched runs once on the pre-patch tree; errors there too are foreign and go into the known-red list for the tree state (cache `known-red`), so later jobs on that state skip the baseline. After a landing the last list carries over while its HEAD is an ancestor, the files are unchanged and the error text is identical. The command then re-runs without the broken targets (`--keep-going` for check/build/clippy, a broken `--test`/`--bin` dropped from a test command); a rerun whose only errors are known red is green for the patch, and the entry carries `knownRed: { files, rerun, clean, note }`. A library file cannot be left out of a test command, so such a red stays red with the note. Solo jobs and trains share it.
- **Sessions in turn** (KIT-T482 item 8, `rr.mjs`): a job carries the submitting `session` (`--session`, else the harness session id). The queue serves sessions in turn, each session's jobs in submit order, and a job never passes an older job of another session over one of its paths; the turn carries across drains (`rr.json`).
- **Incremental caches** (KIT-T483/T500, `incremental.mjs`): after every suite run (nothing building) the daemon drops each incremental unit (full `<crate>-<hash>` name, so lib, test harness and check units are kept apart) unused for `incremental_keep_hours` (default 24; `off` disables), never one written in the last 15 minutes, and sessions a killed build left `-working`. A delete renames the unit to a `.trash-` name first; a failed delete leaves only that name, swept by the next prune. The suite line in the daemon log reports before/after. `node scripts/broker/incremental.mjs --root <checkout> [--keep-hours N] [--dry-run]` runs it by hand.
- **Link-failure retry** (KIT-T500, `link-recover.mjs`): a daemon-run command whose log shows `linking with � failed` and `undefined symbol: anon.*.llvm` (a stale incremental cache) has the incremental units of the crates whose rlibs the linker's `>>>` lines reference (the stale library) and of the crate named in `could not compile` (the linking test) cleared (all crates if neither) and runs once more. A `builds --run` command (`detached-recover.mjs`, KIT-T1780) gets the same recovery inside its own time limit: once only, only when no live build hold shares the target's checkout (it waits up to 60 s, else clears nothing and says so), with a `[broker]` line in the output and `recovered` on the record. The log gets a `[broker] link failure �` line and the result `recovered`.
- **Hand-built full suites** (KIT-T500, `landgate.mjs`): under `land_gate: affected` a `cargo test` command naming 8 or more `--test` targets counts as suite-shaped like an unfiltered `cargo test`: it leaves the landing gate (listed in `selection.dropped`) and the suite cadence covers it on committed HEAD. Workers should not enumerate every test target.
- **Queue stats** (`stats.mjs`): `node scripts/broker/stats.mjs --root <checkout> [--split <ISO time>]` reads the result files: jobs, builds, trains, waiting split into behind-a-running-job and no-job-running, median and p90 wait, median run and first-command time, before/after a moment.
- **Watchdog and landings** (KIT-T493, KIT-T496): the daemon beats in every phase: commands, and the landing's git calls (commit, the repo's pre-push gate, push, the pin commit and push) run beside a pulse (`run-pulsing.mjs`). wait/submit kill a daemon silent for `stall_kill_s` (default 180; 0 never kills), but never one whose phase is a landing phase or whose journal is past its commit; the kill goes to `killed.json` and into the job's next result (`killed`). At the local commit the journal is re-based (`committed` in inflight.json): a restart whose HEAD still holds the commit restores nothing and finishes the landing (`resume.mjs`; result `resumed`); a remote that moved meanwhile drops the commit to the remote tip and fails the job for a resubmit. A replacement daemon is started by `launch.mjs`: on Windows through Win32_Process.Create (hidden, outside the caller's process tree), elsewhere detached; it logs to `target/broker/logs/daemon-<time>-<pid>.log` (`--log auto`).
- **Resumed test runs** (KIT-T518, `test-record.mjs`): a restart after a stop, crash or watchdog kill reruns a `cargo nextest run` (or an alias expanding to it) with only the tests not yet passed. The command's streamed log keeps one `PASS` line per finished test; the restart reads it into `<broker home>/testrun/<job>.json` and adds `--no-tests=pass -E "not (<passes>)"`, ANDed with the command's own filterset (more than one `-E`, or a name with a space or parenthesis, runs in full). The record is keyed by the tree state, the patch and the commands: any change discards it and the run is full. The exclusion is cut off at about 7000 command characters (cmd.exe limit), so a very long list resumes partly, never wrongly. The command entry carries `resumedSkipped: N`; the record goes with the job's result. Trains, suite runs and plain `cargo test` do not resume.
- **Takeover** (KIT-T524, `takeover.mjs`): before a daemon runs a job it looks in every lane's and the root's home for an unfinished journal (`inflight.json`) that names the job, whose daemon is dead and which is not past a landing commit or a linked job's submodule push, and puts its pre-images back. A job an old-runtime root daemon half-applied in the root home therefore runs on the submodule's lane daemon instead of looping `dirty` on its own partial apply. Dirt with no journal for the job, a journal for another job, or a live daemon's journal still blocks.
- **Command timeout and running cancel** (KIT-T676, `command-limit.mjs`, `cancel-running.mjs`, `run-abort.mjs`): a job command the daemon runs has a budget of `command_timeout_multiple` (default 4) times the longest passing run of that exact command in the results, never below `command_timeout_floor_s` (default 600; 0 turns the timeout off). The budget is checked, not a blind kill (KIT-D137, `build-checkpoint.mjs`): every 5 minutes (`CLAUDE_KIT_CHECKPOINT_MS` moves it; a budget under 5 minutes is the interval) the broker looks at the command's process tree and log and writes a line to the command's log, its stderr and the waiter's heartbeat (`wait.mjs`) saying what is building (crates compiled so far, the test target running), cold or warm against the recorded passing run with the time left by it, and which foreign cargo builds share the machine. A command whose log grew or whose tree used CPU since the last check continues, however long it has run; one with neither is stopped at the check, so a stalled build never sits for half an hour. Past its budget a command that prints nothing and runs no compiler is a hung test and is stopped. The command entry carries `aborted: { kind: "timeout", message }` (the message says `stalled` and the reason for a stop at a check), its log ends with a `[broker] timed out` line and the job fails `timed out`; a train that times out fails whole, without bisection. `broker.mjs cancel <id> --running` kills the running job's command tree the same way; the job ends `cancelled` (in a train only the named member does and the rest rebuild without it). A job in its landing phases (commit, pre-push gate, push, pin) is never cancelled or timed out by this: the cancel is refused.
- **File-lock retry** (KIT-T675, `file-lock.mjs`): a command whose log shows cargo's `failed to remove file `<path>` … Access is denied (os error 5)` runs again after 1 s, 3 s and 8 s; each retry logs the processes running that executable (Win32_Process by path) or says none does (a scanner). The result's `recovered` carries the notes.
- **Batch window** (KIT-T683, `batch-window.mjs`; `batch_window_s`, default 0 = off): with a value above 0 a lone trainable job waits up to that long for a peer while two or more sessions have been active in the last 10 minutes; a second queued job, an expired window, a single active session or a non-trainable job (manifest, pin, test-only) releases it at once. Replaying the 2026-10-28 dirt-empire queue (247 jobs) at 60 s and 90 s saves 1 build of 238 and raises the median wait: only 20 of 134 trainable jobs had a disjoint peer within 60 s (36 within 5 min), so the default stays off.
- **Tiered tests, on request** (KIT-D110, promoting ST-D254/ST-D255; superseded as a default by KIT-D162, KIT-D163, KIT-T1115): without a `broker:` setting a project gets `land_gate: check` (compile check, the envelope's own tests) and a nightly SUITE SLOT (`nightly_at`, default "02:00" local) that only marks the full suite due: it runs after `approve-suite`, when the queue is idle, then the `nightly:` commands (the GPU, golden and performance tiers, e.g. `cargo t -P render -j 1`) on the committed HEAD, and files a regression naming the causing commit on red. `land_gate: affected` brings back the tests the changed paths map to. A project keeps the tiers out of its default test profile. `land_gate: full` or `suite_every: N` (the landing-count cadence, no nightly tiers) are the other choices. A render-crate trigger for the tiers is not built. `decision-promotion.mjs` (KIT-D111) lists project decisions about kit or framework concerns that no KIT/RG decision cites.
- **Check tree** (KIT-T698, KIT-D114; `check-tree.mjs`, `check-run.mjs`, `live-patch.mjs`): the maintainer's checkout holds landed code only. A check-only job, a train of them and the gate of a landing apply the patch, build and test in a git worktree the broker owns at `target/broker/check/<repo>` (synced to the live HEAD between jobs and kept for incremental builds; a superproject's submodules are worktrees at the recorded sha; a submodule lane has its own). A landing runs its gate there first, then writes the live tree once and lands on that evidence (the green cache) without building again. `broker status` and orient print `live tree: landed code only` or `live tree: PATCHED by <job> (<why>)`; the marker (`live-patched.json`) is set only for a landing write or a fallback run and cleared when it ends, and `phase.json` is removed when a job finishes. If the worktree cannot be made the job runs in the live checkout and the marker says so; `check_tree: false` turns it off. Check-only jobs no longer take the live submodule tree lock, so a root job does not wait on a submodule job for them.
- **Heartbeat** (`heartbeat.mjs`): `wait.mjs` prints the job's queue position, or its running time and command, every `--heartbeat` seconds (default 60).

## Implicit runs (KIT-D195, KIT-T1115)

A worker names the tests covering what its patch touched and the broker runs them before the landing commits; no landing or
push runs the full suite, which is the daily run on a quiet machine. The broker starts no test the worker did not name: every
other run that starts a test is listed here with the ONE setting that turns it on. A `cargo check` is a build, not a test, and
is listed too because Rust builds are slow.

| Run | Starts a test? | Default | Setting |
| --- | --- | --- | --- |
| a patch's own `--test` commands | yes, the ones named | on: the worker asked | none (name no `--test` to run none) |
| a patch that names no command | none; the compile check only (a patch can run no process: `patch_check: off`) | compile check of the touched packages | `patch_check: touched \| workspace \| off`; `verify_default: [cmds]` makes every no-command patch run those (the old default was `cargo test --no-fail-fast`) |
| landing gate | mapped tests only under `affected` | `land_gate: check`: compile check + named tests | `land_gate: affected` (mapped tests, `affected.mandatory`), `full` (the job's commands as given) |
| `affected.conformance` | yes, the configured framework conformance test, on a landing that maps to its test target | off (no command configured) | `affected.conformance: "<cmd>"` |
| submit precheck | no: `cargo check` of the touched crates + `node --check`, in its own tree | on | `precheck: false` |
| auto-pin job in a consumer | no: it compiles the consumer crates that use a changed framework crate | compile check | `land_gate` |
| failure attribution and known-red baselines | a re-run of a failed command on the pre-patch tree | off: a failed named test fails the job | `attribute_failures: true` |
| deferred foreign tests, idle re-run | yes | off (and none recorded without attribution) | `recheck_deferred: true` (with `attribute_failures: true`) |
| full suite (`suite`, `nightly:`, a lane's `suite:`) | yes | never by itself: a due suite is recorded `AWAITING APPROVAL` | `node broker.mjs approve-suite --root <checkout>` approves ONE run (KIT-D160) |
| rapid-game once-a-day full suite (`daily-suite.mjs`, KIT-T1963) | yes, `npm run check:daily` (else `check:all`) on origin's main, in a broker check tree under `rust/target/daily-suite` | on: rides the nightly `claude-kit-build-sweep` task, waits for a quiet machine, never before a push, one regression per failing set | `build-sweep.mjs --daily-suite` (the task's argument) |
| `gate_prebuild` | no: builds the pre-push gate's test binaries (`--no-run`) | off (no command configured) | repo entry `gate_prebuild` |
| repo pre-push gate | the repo's own hook, whatever it runs | off | repo entry `pre_push: true` |
| `submit.mjs --measure` | yes, the named commands, in an idle slot | the worker asked | none |
| a landing's re-verify after a rebase | the same commands the landing already ran (the compile check and the named tests) | on | none |
| train bisection after a red | the members' own commands again | on | `batch: 1` (no trains) |

The default config after KIT-T1115 (no `broker:` setting for any of these): `verify_default` empty, `land_gate: check`,
`patch_check: touched`, `attribute_failures: false`, `recheck_deferred: false`, the full suite approval-only. A project turns the
implicit test runs on with `land_gate: affected` (or `full`), `verify_default: ["cargo test --no-fail-fast"]`, `attribute_failures: true` and
`recheck_deferred: true`. The cargo-free test fixtures set `BROKER_LEGACY_DEFAULTS=1`, which restores the pre-KIT-T1115 defaults for them only.

## Coexistence with a hand-driven writer

The daemon pauses (job stays queued) when the checkout holds a modified tracked file that
matches `broker.dirty_blocks` (default `**/*.rs`, `**/Cargo.toml`, `**/Cargo.lock`) or is a path
the job's patch edits, writes or deletes; or an untracked file matching `broker.untracked_blocks`
(default: derived from the checkout's tracked crates and `[workspace] members`, so cargo-built
new files like `tests/*.rs` pause it and an untracked standalone crate outside the workspace does not;
`**/*.rs`, `**/Cargo.toml` when no Cargo.toml is tracked). Any other dirty tracked
file (a hot-edited asset script) and other untracked files (assets, images) never pause it.
Every Cargo.lock in the repo and in each checked-out submodule (`locks.mjs`, KIT-T519: `rapid-game/rust/Cargo.lock` under a superproject job) is journalled with the patched paths, so a check-only run restores
what cargo rewrote, and a lock the run created is removed; a daemon killed mid-run gets the same restore at its next start. Check-only runs touch the live tree for the length of the run;
`broker pause` before a long hand edit, `resume` after. The daemon never commits the writer's
changes: landing is by explicit paths.

Who holds a paused tree (KIT-T568, `hand-hold.mjs`): the dirty result and its message list the dirty
paths; `wait` prints them with the hold's age and the session whose write ledger holds those paths
(`session <id>`, a probable holder, not proof); `broker status` shows the same line; the daemon log
carries it on every pause; after 5 minutes the self-check raises `hand-edit-hold` into
`health.json`, which orient prints as a `!!` line. A daemon started over a dirty tree (submit, wait
or by hand) names the paths and session at once. A hand edit to a build input of a lane whose daemon is
live gets a one-time warning from pre-write (`hooks/lib/broker-hand-edit.mjs`) naming the daemon, the
queue depth and `broker pause`. The edit is allowed: the pause is the design, the silence was the bug.

## Patch envelope

```
*** edit crates/x/src/lib.rs
<<<<<<< SEARCH
exact old text
=======
new text
>>>>>>> REPLACE
*** write crates/x/tests/new.rs
full content of a new file
*** delete old/path.rs
```

Flags: `--root --ticket --title --test <cmd> (repeatable) --repo <name> --land --revises <id>`.

## Job and result

Job (`queue/<id>.json`): `{ id, repo, base, ops, files:{path:blob}, commands, land, ticket,
title, revises, revision, submittedAt }`.

Result: `{ id, revises, revision, ticket, base, head, status: passed|failed|gate|stale|dirty|
landed, phase, gate:[{path,check,msg}], stale:[{index,path,reason,excerpt,since}],
commands:[{cmd,composed,exit,durationMs,log,logTail,errors,failedTests}], diffStat,
landed:{sha,superSha}, dirtyEntries, message, startedAt, finishedAt }`.

## Submodule patches (`--repo rapid-game`)

Paths are relative to the submodule; the whole protocol runs inside it (commit, push). A green
land then pins the superproject with a pathspec-only commit
(`chore: pin rapid-game <sha> — <title> (implements <ticket>) [no-log: submodule pin]`); it
refuses if anything is already staged and asserts only the pointer is staged.

**Stale pins** (KIT-T515, `pin-stale.mjs`): a landing `--pin name=<sha>` is refused with `stale` (phase `pin`, both shas named) unless <sha> equals or descends from the gitlink the superproject's HEAD records, checked at run time and again right before the commit, so a job that waited behind a newer pin never moves the gitlink backwards. A check-only job may build with any pin.

## Linked jobs (a superproject patch that also edits its submodule, KIT-T482 item 4)

A superproject job may edit paths inside a submodule, written from the superproject root (`*** edit rapid-game/crates/rg-ui/src/x.rs`). Those paths plan against the submodule commit the superproject records (`linked.mjs`), build and test together with the consumer change, and land as one unit: the submodule commit goes out first (with its own pre-push gate, on its `main`), then ONE superproject commit carries the consumer paths and the new gitlink. A red run lands neither half. If the superproject push fails after the submodule landed, the submodule stays at its pushed commit (its files are not restored) and the result names the sha to resubmit the consumer half with `--pin`. Once the submodule half is pushed the journal is re-based (`linked`, with the consumer files' patched bytes), so a daemon that dies before the superproject push is finished on restart (`resume.mjs`): the consumer files are put back, the commit is made unless git already made it, and pushed. A linked job never rides a train.

## Config — `broker:` in `.ai/config.yml`

```yaml
broker:
  target_dir: D:/dev/stiletto-2349/target   # the shared CARGO_TARGET_DIR
  parallelism:
    jobs: auto                               # default: every core the RAM feeds at 4 GiB a job (os error 1455 = pagefile); a number pins it
  verify_default:                            # absent = none: a patch that names no --test runs the compile check only
    - cargo t                                # the project's fastdev alias; every no-command patch would run it
  # untracked_blocks: ["crates/**/*.rs"]   # absent = derived from the cargo layout (see above)
  dirty_blocks: ["**/*.rs", "**/Cargo.toml", "**/Cargo.lock"]   # tracked edits that pause the queue
  land_gate: check                           # default check = compile check + the job's own tests; affected = + mapped tests; full = the job's commands as given
  patch_check: touched                       # touched (default) | workspace | off: the compile check of a patch, never a test
  attribute_failures: false                  # default false; true re-runs failed named tests on the pre-patch tree
  recheck_deferred: false                    # default false; true re-runs deferred foreign tests while idle
  affected: { check: "cargo check --offline --workspace --all-targets", test: "cargo t --offline" }
  suite: ["cargo t --offline", "cargo run --offline --release --bin probe"]   # default verify_default
  suite_every: 3                             # landings between suite runs; default 1
  runner: nextest                            # default cargo; nextest merges a job's per-target test runs
  batch: 8                                   # most disjoint queued jobs one build carries (trains); 1 = one build per job
  incremental_keep_hours: 24                 # after a suite run, drop incremental caches unused this long; off disables
  stall_kill_s: 180                          # wait/submit replace a daemon silent this long; 0 never kills
  repos:
    - { name: stiletto,   path: ., main: main, remote: origin }
    - { name: rapid-game, path: rapid-game, main: main, remote: origin, submodule: true, pin_in: . }
```

**A repo with no git remote** (KIT-T1122, `no-remote.mjs`): `remote: none` on its `repos:` entry. A landing is a local commit on `main`: nothing is fetched, rebased or pushed (`sync-push.mjs` returns at once), so no landing can fail on a push. A `submodule: true` lane with a remote pushes as always, and its pin lands in the remote-less root as a local commit (a root `--pin <sub>=<sha>` job, or `repinSuperproject`). An absent `remote` key still means `origin`. Refused at config read: `remote: none` on a submodule lane (a pin names a commit on the submodule's remote) and with `pre_push: true` (nothing is pushed for the gate to precede). The gitlink rule is unchanged: a pin needs the framework sha on the framework's own remote.

Defaults: `target_dir` `<root>/target`; `jobs` auto (`scripts/broker/jobs.mjs`); `verify_default` none (the approved suite's default is `["cargo test --no-fail-fast"]`);
`land_gate` check; `patch_check` touched; `poll_ms` 2000.

## Guards

- `patch-worker` is read-only by tool list (`Read, Grep, Glob, Bash`), so `dispatch-guard`
  admits any number beside a writer.
- `dispatch-guard` check `broker-owned-tree`: while a live daemon holds a tree's lock, a
  writer-capable dispatch into it is blocked and pointed at `patch-worker`. Escape: the
  maintainer's quoted `[maintainer-asked-parallel: …]`; ignore-file id `broker-owned-tree`.
- Follow-up: a hard `patch-worker-guard` PreToolUse hook (blocks cargo and mutating git for that
  agent type) once a logged Bash payload from inside a subagent is shown to name the type.

## Tests

`node --test "scripts/broker/*.test.mjs"` over throwaway cargo-free git fixtures (a real
submodule included), plus `node hooks/dispatch-broker.test.mjs`.

- **One queue per repo, one directory per broker** (KIT-D096, KIT-D097, `lanes.mjs`, `reroute.mjs`, `cargo-scope.mjs`): a broker owns writes to ONE checkout directory and serves Cargo workspaces only. Nothing locks or waits across directories: two checkouts of one remote (two rapid-game directories, two repos) never share a lock or queue, and a push that loses a race with another checkout is refused by the remote and takes the refused-push path (fetch, rebase, re-gate, push; `sync-push.mjs`). The root lane serves every repo that is not a submodule; each `submodule: true` repo is its own lane under `target/broker/lanes/<repo>/` with its own queue, lock, results and daemon (`broker.mjs --lane <repo>`). `submit` writes a job to its repo's lane and starts that lane's daemon; `wait` and `cancel` find the job's lane by id; `status`, `stats` and orient cover every lane. A job found in the wrong lane is handed over. A submodule lane lands and pushes only; the superproject pin is a root-lane `--pin <sub>=<sha>` job, so no lane writes another repo. Inside one checkout the lanes DO wait on each other for the submodule's working tree (KIT-T517, KIT-T561, `subtree.mjs`): a root-lane job that runs cargo, pins or edits a path in the submodule takes that tree's lock and waits while the submodule lane runs a job or its pre-push gate, then the lane yields back. KIT-T680 tracks building the superproject against a snapshot of the pinned commit instead. The dispatch guard does not block lanes against each other: it blocks a writer only for a build input owned by a live lane (a `rapid-game/` path belongs to the rapid-game lane, everything else to the root lane), and a brief with no `[paths:]` is blocked by any live lane, named in the message. No landing orphans a commit: no force, mirror, delete or `+refspec` push; a push that cannot complete parks its commit on `refs/broker/undone/` and the result names the ref and sha; a gitlink is committed only for a submodule sha already on the remote's main; a lane whose submodule is detached at commits on no branch pauses naming the sha (`no-orphan.test.mjs`). A checkout with no tracked Cargo.toml is refused by `broker.mjs` and `submit.mjs` and ignored by the dispatch guard, and repos without a `broker:` config (claude-kit, Node repos) are never brokered. The broker owns only files whose change can fail a compilation (`build-globs.mjs`: `*.rs`, `Cargo.toml`, `Cargo.lock`, `.cargo/config*`, `rust-toolchain*`, plus `include!()` targets from `build-inputs.mjs`); docs, `.ai/`, scripts no build reads and `include_str!`/`include_bytes!` data (`.rhai`) are written directly, never pause the daemon, and a writer dispatch declaring only such paths (`[paths: a, b]`) passes the guard. Enforced by `scope-invariants.test.mjs` (no lock, queue or state path outside the checkout; non-Cargo refusal), `build-scope.test.mjs` (what pauses), `push-race.test.mjs` (two checkouts land at once, neither waits) and `hooks/dispatch-broker.test.mjs`.
- **Broker stats** (KIT-T506, `metrics.mjs`): `broker.mjs stats [--since 24h|7d|<ISO>] [--json]` reports queue wait, build/test/gate minutes, failure and red rates, batch sizes, per-session waits, stall kills, recovered/resumed/retried counts and the share of greens within 1.5x the single-job wall time (ST-T904); orient prints a 24 h rollup line.
- **Suite never holds a job** (KIT-T504, `suite-yield.test.mjs`): a queued job in any lane cancels a running suite within one poll. A suite put off `suite_max_landings` (default 10) landings or `suite_max_hours` (default 2) is reported OVERDUE in `broker status` and still waits for an empty queue; it never runs between queued jobs.
- **Warm, scoped submodule gate** (KIT-T559, KIT-T561, `prebuild.mjs`, `suite.mjs`, `gate-exclusive.test.mjs`): a repo with `pre_push: true` and `gate_prebuild: "cd rust && cargo t --no-run"` has every landing that reaches a crate build the gate's test binaries (the gate's own command and feature set, so the same fingerprints) after the job's tests, once per train; the gate then compiles nothing. The gate runs under the lane's submodule tree lock, so a root-lane job that builds over the tree waits and idle work yields (`lane-busy.mjs`): no other lane's cargo shares the target dir during a gate. A repo entry `suite: "npm run check:all"` gives that lane its own idle full run on the cadence, filing a regression naming the causing commit on red; a queued job in any lane cancels it.
- **Auto-pin** (KIT-T563, `autopin.mjs`): a consumer marks its submodule `auto_pin: true`. Every push of that submodule queues a pin-only job (`--pin <sub>=<sha> --no-patch --land --auto-pin <origin>`, KIT-T562) in each registered consumer's own queue through its own `submit.mjs`, whichever checkout landed the commit; nothing waits across checkouts. A consumer's missing commit is fetched at submit. A pin job (`pin-scope.mjs`, KIT-D211) maps the files between the old and new gitlink to framework crates and compiles the consumer's own crates that depend on them, per its `Cargo.lock`, running none of their tests; under `land_gate: full` the verify commands' build form is narrowed the same way. A framework file no crate owns (a workspace manifest or lock) reaches every consumer crate that uses the framework; a delta no consumer crate uses compiles nothing and the landing says so; with no `Cargo.lock` or no readable delta the whole check runs. **The pin's limit: a framework update that compiles but changes a game's behaviour is not caught by the pin.** A red pin keeps the old gitlink and files a bug in that consumer's repo; a stale pin files nothing. A `--pin` job with no operations (empty envelope or `--no-patch`) is valid anywhere. A session also pulls and pins at its own start (KIT-D141, KIT-D157; no ticket): the `framework-pin` SessionStart hook (`hooks/framework-pin.mjs`) reports the delta, the crates that may break and a conflict forecast without touching the tree.
- **Package-scoped checks** (KIT-T516, `alias.mjs`): a project cargo alias carrying `--workspace` (stiletto `t`) overrode `-p`, so `cargo t -p sim --lib` ran the whole workspace; a command naming `-p` is expanded without the workspace flag. The base re-run for attribution was already cached per tree state and command (`baseline.mjs`); it only re-ran because the widened command had not been seen.
