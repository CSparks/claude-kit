---
id: KIT-T2254
title: Under load most kit hooks are ended at their time limit and the call passes unchecked, not only pre-write (KIT-T2247 fixed that one).
type: bug
status: doing
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T09:29:16Z
updated: 2026-12-24T10:11:38Z
---

## Description
Under load most kit hooks are ended at their time limit and the call passes unchecked, not only pre-write (KIT-T2247 fixed that one). Counted by the KIT-T2247 agent over the last 12 hours of transcripts to 2026-12-24: pre-write 630 endings, shell-writes 358, legacy-freeze-gate 294, registry-guard 160, tree-liveness 105, holder-beat 93; wall time median 22 to 40 s, up to 110 s. Every gate except pre-write still passes silently when ended, and an ended commit-gate lets the file commit with its recorded unchecked lines never judged afterwards. Cause of the stalls not established: probe runs took 0.5 to 2.6 s, time inside a hook is process starts at 50 to 150 ms each. Lead: Windows Defender at 3.5 to 5 cores during builds (KIT-T2249)

kit-bug-shape: cap:bug:under-load-most-kit-hooks-are-ended-at-their-tim:541cbb97
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
### Cause, from the last 48 hours of transcripts
- What makes one run pass 15 s: **not established**. What endings follow is established: load from the whole machine.
- Share of tool calls (13,852) with an ended hook, by sessions calling tools in the previous 2 minutes: 1 = 0.2%, 2-3 = 3%, 4-5 = 11%, 6-8 = 15%, 9+ = 13%. By build commands in flight: none 6%, one 13%, two or more 15%. Calls within 10 s of each other barely matter (9-11%).
- `lint.mjs` (recorded on every run, never ended) p50 1.3 s with under 3 sessions and no build, 5.2 s with 6+; p99 up to 38 s. One smooth heavy tail: contention, not one blocking call.
- Transcripts keep few silent hook runs, so a per-hook "ended share" from them is not a rate. The endings counted in the description are counts.
- Ruled out as the cause: reading every ticket after a kill (130-150 ms for 1,341 files); memory (27.8 of 64 GB free when measured). Not measured: Defender alone (KIT-T2249), git locks.
- Probe at 78-96% CPU: the 23 PreToolUse hooks of one Bash call, started together, all done in 1.0-1.8 s; no ending reproduced.
- Node's compile cache gave no gain (tried both ways, four rounds).
- An ended run now prints `boot, payload, hook, after` ms in its stderr line, so the next ended hooks in the transcripts name the step.

### Processes per Bash call
- Before: 68 node (23 PreToolUse hooks x launcher + child, 10 PostToolUse, plus riders) and 19 git = 87. About 10 s of node CPU.
- After: 68 node and 2 git = 70. Write and Edit calls not measured.
- Not done: the second node process of every hook (33 of 68). Hooks read fd 0 and call process.exit, so running them inside the launcher means reworking every hook and running the full suite.

### What an ended gate means
- Caught later: `pre-write` (recorded, judged at commit), `hand-write-detect` (refuses when ended), `source-shell-gate` (a shell write it misses is seen by hand-write-detect), `claims-release-gate` (claims.mjs refuses without its nonce), unchecked files under an ended `commit-gate` (judged at the next commit).
- Protective, **passes silently, nothing checks later**: `commit-gate`'s other checks (ticket citation, another session's files, duplicate ids, evidence), `tree-delete-gate`, `branch-guard`, `worktree-guard`, `upstream-gate` (a public post or push), `registry-guard`, `store-shell-gate`, `license-guard`, `legacy-freeze-gate`, `holder-beat` (two writers on one file), `build-wrap`, `python-stdin-gate`, `test-exe-in-place-gate`.
- Discipline or advisory, may pass: `query-gate`, `broker-wait-gate`, `broker-log-gate`, `wait-poll`, `dispatch-guard`, `dispatch-label`, `workflow-gate`, `plan-exit-gate`, `question-gates`, `resume-check`, `tree-liveness`, every Stop gate.
- Recorders, not gates: `broker-agent-tag`, `row-tag`, `progress`, `shell-writes` (ended: own writes go uncredited, so a later commit is refused, the safe side), `tool-write-record`.

### Handoff
- **Maintainer's choice, not built:** the gates that judge a command before an act that cannot be undone (delete, branch switch, public post or push, registry write) can only be made to hold by refusing when ended. A refusal limited to commands that name such an act would be far rarer than the share of calls with any ending; its rate is not measured.
- A held file committed past an ended `commit-gate` is judged at the next commit that reaches the unchecked step; a push alone does not judge it. Adding it to push belongs in `commit-gate.mjs` or a pre-push hook; `commit-gate.mjs` was held by another agent (KIT-T2252) and was not touched.
- A failing held file that is already committed holds every commit in that repo until it is fixed.
- Next step for the stall: read the `boot, payload, hook, after` numbers of new endings (search the transcripts for `limit and was ended`).
- `hand-write-detect.test.mjs` did not finish in 100 s and runs against another agent's uncommitted `hand-write-detect.mjs`; not counted.

## History
- [2026-12-24 09:29] (created) bug — Under load most kit hooks are ended at their time limit and the call passes unchecked, not only pre-write (KIT-T2247 fixed that one).
- [2026-12-24 10:06] (landed) 502ca730 The repo a hook is in is read from its folders, not asked of git (implements KIT-T2254)
- [2026-12-24 10:06] (landed) 2a8b4e1b A held file committed past an ended commit-gate is judged at the next commit (implements KIT-T2254)
- [2026-12-24 10:11] (status) todo → doing
