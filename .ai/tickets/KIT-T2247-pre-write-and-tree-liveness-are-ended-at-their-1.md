---
id: KIT-T2247
title: pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2238, KIT-T1945]
files: [hooks/lib/unchecked-writes.mjs, hooks/pre-write-unchecked.test.mjs, hooks/compat-core.mjs, hooks/commit-gate.mjs, hooks/pre-write.mjs, hooks/tree-liveness.mjs, hooks/turn-writes.mjs, hooks/lib/paths.mjs, hooks/lib/broker-hand-edit.mjs, hooks/lib/hook-limits.mjs, hooks/commit-foreign-credit.test.mjs]
supersedes:
superseded_by:
created: 2026-12-24T08:06:52Z
updated: 2026-12-24T09:08:03Z
---

## Description
pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its 15000 ms limit and was ended' as hook_success), so the quality gates are silently skipped; seen 2026-12-23 23:48-23:49 on three Edit/Write calls of one agent in the claude-kit checkout (found while fixing KIT-T2238)

kit-bug-shape: cap:bug:pre-write-and-tree-liveness-are-ended-at-their-1:3736d6df
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Measured 2026-12-24. Transcripts, last 12 h: 7582 hook runs; every gate is ended at its limit, not two (pre-write 630, shell-writes 358, legacy-freeze 294, ... tree-liveness 105), launcher CPU median 0.2-0.5 s, wall median 22-40 s, max 110 s; the stall is machine-wide and trimming two hooks cannot end it. Probe under load (builds running; no at-rest figure): the time is process starts, mostly git, 50-150 ms each with spikes past 1 s. Interleaved old/new medians of 5: pre-write Edit 1706 to 954 ms (git starts 10 to 6), pre-write Write 1204 to 725 (8 to 4), tree-liveness other repo 1801 to 658 (7 to 4), same repo 1190 to 474 (4 to 2); an ended pre-write now costs 683 to 1100 ms after a 300 ms limit (the record and its prediction). Change: lib/unchecked-writes.mjs records the file when compat-run ends pre-write; commit-gate judges the lines the commit adds (length against HEAD) and only a pass clears the record; no later Edit, Write or confirmation does. tree-liveness only warns: an ended run stores nothing, so the next write evaluates again. Not covered: every other gate still fails open when ended; a launcher that is itself cancelled or never receives its payload records nothing; a replay that crashes holds that file's commit until the check runs. KIT-T2238 leftovers: the launcher also records the prediction a finished pre-write leaves (Edit and Write), so both are covered.
### comment #1 [2026-12-24 09:07] @claude
Landed bb6a7005, runtime bb6a7005. Tests on the staged tree: pre-write-unchecked 10, shell-attribution 73, commit-foreign-credit, compat-run-limit, commit-gate, tree-liveness pass. In the shared working tree shell-attribution has one failure (the KIT-T1010 rewritten-file control) that the staged tree does not: the uncommitted hand-write-detect.mjs change of another writer excuses a shell rewrite when the record lands after it.

Second pass: the checks keyed on a new file (crate folder, store item creation, doc-tree header) passed silently on replay because the file is on disk by then; the launcher now records whether it existed. A deleted held file ends its record; a staged file that cannot be read holds the commit. Gaps left: a doc-tree header is judged as if only that file were new, so two files of one new folder written before the commit pass; a comment block over the limit is judged by its first line, so ended edits that extend an older block pass; a commit-gate itself ended at its limit judges nothing, and lines already in HEAD are never judged. KIT-T2238 leftovers are both closed (Edit and Write). The 15 s stalls were not reproduced: probe runs took 0.5 to 2.6 s, so their cause is not established.
### comment #2 [2026-12-24 09:32] @claude
Security review of bb6a7005 and 54f99037, confirmed by reading and not run (file not edited by this session). hooks/lib/unchecked-writes.mjs:80-83: when git diff succeeds but prints no plain hunk header, lines is an empty list, so the write counts as adding nothing and is never judged. That needs color.ui=always, a file git treats as binary (a NUL byte, or a -diff attribute) or a textconv. Neither colour setting is set on this machine and hooks/commit-gate.mjs has no diff attribute, so ordinary files here are judged. Suggested: add --no-color --no-textconv --text to the diff, and use null (every line judged) when no hunk is parsed but the content differs from HEAD.

## History
- [2026-12-24 08:06] (created) bug — pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its…
- [2026-12-24 08:12] (landed) ce47bfc5 Ticket: the landing line, the residuals and the links (implements KIT-T2238, KIT-T2247)
- [2026-12-24 08:51] (files) set 11 paths, list now 11
- [2026-12-24 09:06] (landed) bb6a7005 A write whose pre-write was ended is judged at commit, and both write hooks start fewer processes (implements KIT-T2247)
- [2026-12-24 09:07] (comment) @claude: Landed bb6a7005, runtime bb6a7005. Tests on the staged tree: pre-write-unchecked 10, shell-attribution 73, commit-foreig (full comment #1 in ## Notes)
- [2026-12-24 09:08] (status) todo → review
- [2026-12-24 09:27] (landed) 54f99037 The commit-time judgement also runs the checks of a new file, and a deleted held file ends its record (implements KIT-T2
- [2026-12-24 09:32] (comment) @claude: Security review of bb6a7005 and 54f99037, confirmed by reading and not run (file not edited by this session). hooks/lib/ (full comment #2 in ## Notes)
