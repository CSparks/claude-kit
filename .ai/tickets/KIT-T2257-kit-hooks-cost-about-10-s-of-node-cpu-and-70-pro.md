---
id: KIT-T2257
title: Kit hooks cost about 10 s of node CPU and 70 processes (68 node, 2 git; 87 before KIT-T2254) per Bash call, each hook running as two node…
type: feature
status: doing
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T10:23:41Z
updated: 2026-12-24T16:06:46Z
---

## Description
Kit hooks cost about 10 s of node CPU and 70 processes (68 node, 2 git; 87 before KIT-T2254) per Bash call, each hook running as two node processes. Measured by the KIT-T2254 agent on 2026-12-24 in a probe at 78 to 96 percent CPU; Edit and Write calls not measured. In 48 h of transcripts 1428 of 13852 tool calls had a hook ended at its limit: 0.2 percent with one session calling tools, 11 to 15 percent with four or more. Candidate: run the hooks of one call in one shared process, and skip hooks that cannot apply. It touches every hook and needs a full-suite run, so it waits for the maintainer. Second choice for the maintainer, in the KIT-T2254 notes: gates before acts that cannot be undone (delete, branch switch, public post or push, registry write) pass silently when ended; refusing when ended, only for commands naming such an act, would close that

kit-bug-shape: cap:feature:kit-hooks-cost-about-10-s-of-node-cpu-and-70-pro:892f77d9
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
### Baseline (2026-12-24, runtime 59e55159, 4 rounds, node CPU counted by an exit reporter in every node process)
- Before a Bash call: 23 lines, 46 node, 2 git, median 9.3 s of node CPU. After it: 10 lines, 22 node, 2 git, 4.0 s.
- Before a PowerShell call: 23 lines, 46 node, 10 git, 9.7 s. After it: 10 lines, 22 node, 2 git, 4.2 s.
- Machine CPU 31-47% before each run, 45-52% during; one cargo build ran beside it, so wall time (1.3 to 15 s) is not a result.
- The harness also starts one bash per hooks.json line; those are not in these counts.

### Mechanisms tried (23 pre-call checks, one process, `echo hello`)
- Worker thread per check: 3.4-3.8 s of CPU, and a worker inside a synchronous git call cannot be ended (process gone after 6.2 s, asked at 1.5 s).
- Plain imports one after another: 0.33-0.45 s of CPU, an empty node process included (0.05 s). Chosen.

### Design
- `hooks.json` gets one line per shell event, `compat-run.mjs shell-checks.mjs`. The checks and their order live in one list (`hooks/lib/shared-run/shell-checks-list.mjs`); every reader of the wiring (entry names, never-ran warning, tests) reads through it.
- The launcher starts one shared process, a lane (`hooks/shell-checks.mjs`), and hands it one check at a time. The lane imports the check's own unchanged file, with exit, stdout, stderr and exit listeners captured per check.
- An exit inside a check throws a signal the fault helper lets through, so nothing after the exit runs.
- A check that runs past 4 s holds its lane; the launcher starts another lane for the checks left and keeps timing the slow one. At its own limit it is ended with its lane and reported as now. A lane that dies charges the check it was running, never the others. A lane that cannot start sends its checks down the old path.
- Limits per check are unchanged. The line's harness timeout is 150 s, as `hand-write-detect` has today.
- Merge: any refusal gives exit 2 with every refusal's text in wiring order; context from other checks follows it. With no refusal, JSON outputs join into one and changed input fields merge in wiring order.
- Per check as now: heartbeat, block record, crash ticket, ended line, riders.
- Switch back, read on every call: `touch ~/.claude/claude-kit-shell-checks-apart` runs each check through the old launcher path; delete the file to return.
- Old wiring in an open session names each check itself and takes the old path untouched. A published runtime without the shared run falls back to the plugin's own tree, so the new line can never run nothing.
- Not built: a resident daemon. It would save the last two process starts per event, and needs its own lifetime, version and crash rules.

Evidence from a road-generator session, 2026-12-24 about 11:00 to 11:15, while Chris reported "There are like 1-3 second delays sometimes where text entry doesn't even register in these terminals."

- Each program start freezes the thread that starts it. A node process ticking every 10 ms started `cmd /c exit` 24 times: start call / tick frozen were equal every time, 49 to 1693 ms (examples 1693/1693, 1513/1514, 1510/1510, 1305/1305). With nothing started the longest freeze was 13 ms. A session that starts hooks from its input thread stops reading keys for that long. The Claude Code thread itself was not traced.
- A start is slow with the machine far from full: 25 starts, 249 to 2285 ms to create, 0 to 16 ms of processor time. Disks C and D 99% idle, processor 23 to 41%.
- 277 new processes in 13 s across the sessions, nearly all bash, node, conhost and git from hooks.
- Not herder: its window answered 531 probes, median 0.1 ms, worst 13 ms.
- Why a start is slow is not proven. MsMpEng used 0.3 to 3.2 cores and about 23,500 other operations a second. InventorySvc used up to 1 core, but starts were slow (1468 and 1419 ms) while it was at 0, so it is not the main cause.

So the number of process starts per call is the figure to cut, not only processor time, and the "last two process starts per event" left without a resident daemon still freeze typing. Worth measuring after the change: starts per call, and the freeze with target/lag/spawn-stall.mjs in road-generator.

Handoff: the full suite runs on an export of aa7e54fa plus the new hooks.json, hooks/README.md and the two comparison scripts, in D:/dev/.kit-t2257-suite (one-commit repo b36a56f). Run id run-20261224180354-fdth, output D:/dev/claude-kit/target/kit-t2257-suite.txt, read with builds --result run-20261224180354-fdth; the broker limit is 1200 s. Not yet done: judge the failures against KIT-T2265 and a run without the change; copy hooks.json from the export into hooks/ with Write; commit it with hooks/README.md, scripts/hook-wiring-diff.mjs, scripts/hook-wiring-diff.test.mjs and scripts/shell-check-cost.mjs; push; npm run publish:runtime at once after; delete the exports D:/dev/.kit-t2257-suite and Temp/kit-t2257-export (unlink node_modules first).
### comment #1 [2026-12-24 18:35] @claude
HANDOFF 2026-12-24 12:35, stopped at the maintainer request relayed by the Rust hook session (KIT-T2283). Wiring NOT landed: the full suite run-20261224180354-fdth was cut off at 1200 s, so it has not passed. Its one failing file, hooks/gate-protocol.test.mjs, fails the same way (67 passed, 1 failed) without the wiring. Code aa7e54fa is on origin/main, unpublished, and inert under the current hooks.json. Finished hooks.json: D:/dev/.kit-t2257-suite/hooks/hooks.json. Uncommitted, keep: scripts/hook-wiring-diff.mjs, scripts/hook-wiring-diff.test.mjs, scripts/shell-check-cost.mjs, and the hooks/README.md edit. Next, only if the interim relief is still wanted before the Rust port: run the test files the suite did not reach in a split run, then land hooks.json, push, publish. Output: target/kit-t2257-suite.txt.

## Results (2026-12-24)

Built: one launcher line, shell-checks.mjs, runs the checks of a Bash or PowerShell call (before, after, after a failure) one after another in one shared process. The check scripts are unchanged. A check holding the process over 4 s is left there and a new process takes the rest; each keeps its own limit, result, ticket and record. Code: aa7e54fa. The hooks.json change is a second commit.

Cost, three interleaved runs against runtime 03840b2f in D:/dev/marblequest, medians. The machine was in use, so wall times are indications only; load is the median before / during.
- Before, Bash echo: 46 node, 8709 ms node CPU, 8006 ms wall, load 65 / 47 %. Now: 2 node, 514 ms, 4582 ms, load 52 / 29 %.
- After, Bash echo: 22 node, 3775 ms, 5553 ms, load 28 / 41 %. Now: 2 node, 468 ms, 2391 ms, load 37 / 40 %.
- Before, PowerShell Get-Date: 46 node, 9159 ms, 18475 ms, load 27 / 38 %. Now: 3 node, 1061 ms, 11728 ms, load 53 / 35 %.
- After, PowerShell Get-Date: 22 node, 4008 ms, 6139 ms, load 14 / 34 %. Now: 2 node, 592 ms, 5114 ms, load 41 / 36 %.
- Before, Bash node probe-build.mjs: 46 node, 8442 ms, 19407 ms, load 22 / 34 %. Now: 3 node, 1091 ms, 10954 ms, load 44 / 45 %.
Git calls are the same (2 or 10). Runs thrown away: four whose probe missed the shared process or broke every node process, and one with 45 of 46 process reports.

Parity: 20 recorded calls, each check as its own process against the shared process: status, stdout, stderr and state files. shell-checks-parity 22 passed (7 calls, with their after events), shell-checks-parity-refused 27 passed (13 calls). Per event and tool the wiring runs the same 155 pairs (scripts/hook-wiring-diff.mjs). One known difference: the checks after a call used to start at once, so whether shell-writes recorded a ticket line commit-stamp had just written depended on timing; now the order is fixed and it is recorded.

Not ruled out: refusing when a check is cut off (Chris's open choice). A cut-off check still has its own answer in lib/limit-end.mjs, so that rule can be set per check. A harness-level onFailure on the group line would apply to all of them together.

Mistake: a throwaway prototype ran without an isolated store and filed KIT-T2261, KIT-T2262, KIT-T2264, KIT-T2269 to KIT-T2276 and KIT-T2278 to KIT-T2281. All are marked superseded; no check is broken.

## History
- [2026-12-24 10:23] (created) feature — Kit hooks cost about 10 s of node CPU and 70 processes (68 node, 2 git; 87 before KIT-T2254) per Bash call, each hook running as two node…
- [2026-12-24 16:06] (status) todo → doing
- [2026-12-24 17:24] (landed) aa7e54fa The checks of a shell command can share one process; the wiring that uses it follows (implements KIT-T2257)
- [2026-12-24 18:35] (comment) @claude: HANDOFF 2026-12-24 12:35, stopped at the maintainer request relayed by the Rust hook session (KIT-T2283). Wiring NOT lan (full comment #1 in ## Notes)
