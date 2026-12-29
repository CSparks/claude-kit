---
id: KIT-T2525
title: process failure (marblequest audio agent, 2026-12-28): changed two source test files (voice/gauge.rs, attacks/tests/likeness.rs) with an…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:04:16Z
updated: 2026-12-29T00:30:45Z
---

## Description
process failure (marblequest audio agent, 2026-12-28): changed two source test files (voice/gauge.rs, attacks/tests/likeness.rs) with an inline python heredoc instead of Edit; source-shell-write caught it only AFTER the write. Both files re-saved through Edit the same turn. Root cause: the agent's auto-mode system text says small file changes by sed, heredoc or short script are fine, which contradicts the standing rule 'Edit source only with Edit and Write', and the agent followed the later text. Prevention: refuse a python/node heredoc that opens a repo source path for writing BEFORE it runs, and have the standing block say it outranks the auto-mode shell-edit allowance.

kit-bug-shape: cap:bug:process-failure-marblequest-audio-agent-2026-12-:fa8c8d93
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
From the transcript of aa27cd25, three script calls: (1) several replaces in one file (python, refused for a chained shell read); (2) sed -i cutting the tail off a test file after a split (refused for the chained tail); (3) two inserts in two files (python, ran, flagged after). The app auto-mode notice saying small edits by sed, heredoc or script are fine appears in 14 rows of the transcript, last 9 rows before call 3. Done in 3e343235: the standing edit rule now ends "auto mode or not" (rule-block 43, subagent-guide-size 7, rules-start 20 and 9, subagent gate guide 5 passed). NOT done: a refusal before the run. KIT-D219 (Chris, 2026-12-24) rules that a shell command is not read to find what it writes, so it needs his change of that decision; the query gate already recognises this script form but only names it beside another refusal (KIT-T2521). Same open point on KIT-T2454.

Closed as far as it goes: no refusal before the run is built and none is to be asked again, KIT-D219 settles that a shell command is not read to find what it writes. The flag after the write and the clearer standing rule (3e343235) stay.

## History
- [2026-12-29 00:04] (created) bug — process failure (marblequest audio agent, 2026-12-28): changed two source test files (voice/gauge.rs, attacks/tests/likeness.rs) with an…
- [2026-12-29 00:28] (landed) 3e343235 Say in the standing rules that the edit rule holds in auto mode too (implements KIT-T2525)
- [2026-12-29 00:30] (landed) 938973d5 Record the hand-over cause and the scripted-edit findings (implements KIT-T2526, KIT-T2525)
- [2026-12-29 00:30] (status) todo → review
