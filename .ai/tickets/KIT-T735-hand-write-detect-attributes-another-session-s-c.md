---
id: KIT-T735
title: hand-write-detect attributes another session's concurrent edits to the current session: with two writers in one checkout, a read-only shell
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-10-30T21:56:24Z
updated: 2026-12-14T22:44:16Z
---

## Description
hand-write-detect attributes another session's concurrent edits to the current session: with two writers in one checkout, a read-only shell call (git status) was blamed for scripts/broker/alias.mjs, cargo-lock.mjs and alias-closure.test.mjs that the other session's Edit/Write changed between this call's pre and post snapshots; the ledger then holds files this session never wrote. Seen 2026-10-30.

kit-bug-shape: cap:bug:hand-write-detect-attributes-another-session-s-c
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed for read-only commands: handWrittenSources treats a pipeline of readers (cat/grep/head/ls/echo...) with no file redirect like a generator, so a change another session lands meanwhile is not attributed. Limit: an interpreter call (node script.mjs) can still be blamed for a concurrent edit; mtime windows cannot separate them, so that stays. Evidence: hooks/hand-write-detect.test.mjs 34 passed (two negative controls, redirect controls).
### comment #1 [2026-11-11 07:19] @claude
Recurred 2026-11-11 while in review: a read-only analyst's 'git log | cut' was blamed by hand-write-detect for scripts/broker/build-run.mjs, a file another session's writer was editing. Not fixed in the field. No fix agent dispatched: the kit agent's writes are refused by the harness classifier this session (see KIT-T892#3).
### comment #2 [2026-12-14 22:44] @chris
source-shell-write gate attributes another live writer's file changes to an unrelated read-only Bash call: a node -e that only read PNG sidecar JSON under target/ was flagged as hand-writing 8 living/*.rhai scripts another agent was saving at the same time. Root cause: the gate diffs the tree before and after the call instead of tying writes to the call's own command; with several writers in one checkout any shell call is blamed for concurrent edits. Fix: attribute only paths the command names or opens, or exclude paths changed through another session's Edit/Write log.

Cause of the 2026-12-14 recurrence: a Codex session working in road-generator (rollout of 15:09) patched the interior scripts with its own patch tool. It runs outside the Claude hooks, so none of those writes is in the accepted-writes record. Comment 2 (marked chris) is the text of an agent capture, not a ruling. Fix 1aee3c6b and 0263eb2b, runtime 0263eb2b: a change that Codex patch records account for by content raises no block (lib/codex-writes.mjs); the file stays in the commit ledger. PARTLY FIXED. Record lag over 117 Codex patch records: median 0.9 s, p90 6.1 s, max 26.8 s, 8 over 8 s; the hook limit is 15 s. Of the four blames of that day, three had their record written before the blame (timing replayed, content proof not replayable); the first one, 8 living scripts, got its record 14 s after the blame and would still be blamed. Only Codex is covered. Outside the declared paths: hooks/hand-write-harness.mjs (private CODEX_HOME) and the new hooks/hand-write-codex-writes.test.mjs. Tests ran with another writer uncommitted edits of copy-landing.mjs and inert-command.mjs in the tree; the published runtime does not hold them. Those edits are the narrowed copy check of KIT-T1938, waiting on a questionnaire drafted in road-generator target/draft-q-copy-landing.json that never reached Chris; its second question asks about a read-only allowlist for inline node code.

Cost of flagging before the waits, not weakened: a hook ended at its time limit while waiting leaves every changed file flagged, including one another agent saved through Edit just before the flag, since a confirmation older than the flag lapses nothing. The commit is then refused until the file is re-saved. Latest hashes: 1aee3c6b, 0263eb2b, 3932f580; later commits in this checkout are 0658489d (reply shape) and ticket records. Not checked: whether a judged command can delete the ledger record itself. A hook ended before the tree comparison finishes still fails open.

Closing the two leftovers. (1) Codex-excused file: the flag now carries a label (never an excuse), and the block note and the commit refusal take their remedy from one function: leave a Codex file out of the commit and commit your own paths by name, or re-save it through Edit or Write to take it over; the refusal no longer calls it a shell write. Late-record case (record up to 27 s after the call, hook limit 15 s): cannot be waited for, so that file is still blamed; the remedy text above is its way out. (2) Ended at its limit: measured on road-generator at rest, the Pre snapshot takes about 1.7 s and the Post comparison 1.4 to 1.7 s, so the old kill lines were the 30 s settle waits (now under one deadline), not the comparison. The launcher now refuses for this hook only: before the call it exits 2 so the call does not run; after it, the call goes to the ledger as unjudged and commit-gate holds every source file changed since that call snapshot until Edit or Write re-saves it; an inert command is let through; every other hook still fails open (compat-run-limit pins it). Tests: hand-write-timeout 11, codex writes 27, ledger 9, detector 90, compat-run-limit 14, compat-run 12, compat-launcher 9, commit-gate 42, riders 17, restore 29, edit sequences 14, last tool write 6, shell attribution 73 passed. Not covered: PostToolUseFailure is not wired for hand-write-detect, so whether a shell call that exits non-zero after writing source is checked is not checked. The Pre snapshot is capped at 5000 dirty entries (claude-kit itself sits at the cap).

## History
- [2026-10-30 21:56] (created) bug — hand-write-detect attributes another session's concurrent edits to the current session: with two writers in one checkout, a read-only shell
- [2026-10-30 22:08] (status) todo → review
- [2026-10-30 22:08] (landed) eb53d21 hand-write-detect: a read-only command (cat, grep, head, git, npm) is never blamed for another writer's edits; implement
- [2026-11-11 07:19] (comment) @claude: Recurred 2026-11-11 while in review: a read-only analyst's 'git log | cut' was blamed by hand-write-detect for scripts/b (full comment #1 in ## Notes)
- [2026-11-21 13:47] (status) review → done — lapsed: 14d in review, no maintainer feedback (KIT-D107)
- [2026-12-14 22:44] (status) done → todo
- [2026-12-14 22:44] (comment) remaining after 1 landed commit(s): reopened: a new capture collided with this lapsed ticket (KIT-D107)
- [2026-12-14 22:44] (comment) @chris: source-shell-write gate attributes another live writer's file changes to an unrelated read-only Bash call: a node -e tha (full comment #2 in ## Notes)
- [2026-12-15 03:58] (landed) 1aee3c6b hand-write-detect: a change that Codex's logged patches account for is not blamed on a shell call (implements KIT-T735)
- [2026-12-15 04:18] (landed) 0263eb2b hand-write-detect: a Codex record silences the block only, and every wait shares one deadline (implements KIT-T1945, KIT
