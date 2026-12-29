---
id: KIT-T2553
title: Process failure: agent a1f661bc rewrote a draft under target/ (target/ways/drafts/outlines.mjs) with a shell heredoc and a node script…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T08:51:07Z
updated: 2026-12-29T08:51:07Z
---

## Description
Process failure: agent a1f661bc rewrote a draft under target/ (target/ways/drafts/outlines.mjs) with a shell heredoc and a node script instead of Edit; no gate stopped it. Root cause: a long multi-place change was batched as a script for speed, and the source-write gate does not look at gitignored files under target/. Prevention: say in the rule and the gate whether drafts under target/ count as repo paths, and refuse or allow them by name.

kit-bug-shape: cap:bug:process-failure-agent-a1f661bc-rewrote-a-draft-u:4b344ee2
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Passed by design, not missed: the source-shell check lets a write into gitignored build output through (header of hooks/legacy/source-shell-gate.mjs; buildOutputJudge). The agent scripted a many-place change to its own draft because one patch script is quicker than several Edits. No new refusal: the standing rule now reads 'on a repo path (target/ apart)', in hooks/lib/rule-block.mjs and the 20 agent definitions, so the text matches the check. rule-block test 43 passed, sync test 12 passed.

Gate test: hooks/source-shell-gate.test.mjs now passes a heredoc and an inline-script write of a draft under target/ (170 passed); hook-session-rules the_lines_equal_what_the_javascript_exports passed. Open: the orientation, the block's habit line (hook-orient notices.rs, hook-core strictness.rs, refused-habits.mjs) still says 'a new file you author, drafts included: the Write tool'. That is advice for making a new draft, no refusal; whether it should also name the build-output exception is not decided.

## History
- [2026-12-29 08:51] (created) bug — Process failure: agent a1f661bc rewrote a draft under target/ (target/ways/drafts/outlines.mjs) with a shell heredoc and a node script…
- [2026-12-29 09:09] (landed) 5fb7da07 The standing rule says build output is not a repo path, as the check already treats it (implements KIT-T2553)
