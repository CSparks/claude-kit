---
id: KIT-T2535
title: process failure (marblequest, launch lane agent, 2026-12-29): two function signatures were changed before their callers, so two other…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T06:16:37Z
updated: 2026-12-29T06:16:37Z
---

## Description
process failure (marblequest, launch lane agent, 2026-12-29): two function signatures were changed before their callers, so two other writers' cargo checks failed for about three minutes. Root cause: the rule 'add new, move users, drop old' covers a rename but the agent did not apply it to a changed signature; nothing warns when an edit changes a fn signature that has callers in files not yet edited. Prevention wanted: name signature changes in the rule line and in the crate-check note.

kit-bug-shape: cap:bug:process-failure-marblequest-launch-lane-agent-20:f3b28717
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Both parts built. (1) The build-rules line now reads "New name or signature: add new, move users, drop old." and the broken-crate note says "rename, reshape or change the signature". (2) An Edit that changes a pub function's signature, while other files of the crate call that name, brings a note naming them (hook-broken-crate-notice, PostToolUse; a note, nothing refused). It comes after the edit landed, so the way out is to send the callers now or add the new form beside the old. It sees only a signature the edit's own old text holds whole (an edit of one parameter line is not seen), matches calls by name (a same-named method of another type is listed too), and ignores private functions. Cost on MarbleQuest's crate: 60-93 ms reading one file at a time, 15-19 ms on eight threads; it runs only on an edit that changes a signature. Tests: notice 7, cost 2, broken_crates 5, rule-block 43, broken-crates.test.mjs no failures.

## History
- [2026-12-29 06:16] (created) bug — process failure (marblequest, launch lane agent, 2026-12-29): two function signatures were changed before their callers, so two other…
