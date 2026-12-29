---
id: KIT-T2532
title: Auto mode voids its review when a kit hook rewrites a shell call's input: 'a hook changed this call's input after auto mode reviewed it'…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T05:36:56Z
updated: 2026-12-29T05:36:56Z
---

## Description
Auto mode voids its review when a kit hook rewrites a shell call's input: 'a hook changed this call's input after auto mode reviewed it' refused the call and every other call of the response (session bd9db1e2, 2026-12-29 02:21Z: 2 Bash, 2 more Bash and 2 SendMessage as 'another call in this response was changed'). Rewriting hooks: broker-agent-tag, claims-release stamp, row-tag.

kit-bug-shape: cap:bug:auto-mode-voids-its-review-when-a-kit-hook-rewri:6caf7cda
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, from the refused calls of bd9db1e2: the whole change the hook made to the 02:17Z background command was its description, "[Opus 5.6] " put in front (row-tag). Auto mode refuses any change, and then every other call of the response. Before it, nine rewritten background calls of the main thread ran and one was voided; after it the main thread wrote its own tag.

Fixed at the one place every change leaves by (hook-core unrewritten): under permission_mode auto no changed input is answered. A change to the same values is dropped; a real one refuses the call with exactly the fields to send, which then pass as sent. Made to hold for all three rewriters: row-tag no longer doubles an unknown-model tag on a resend (it would have refused for ever), and claims-release leaves a command carrying its own unused stamp. Cost: a background call sent without its tag or build prefix is refused once. Other permission modes are unchanged.

Tests: hook-core unrewritten 2, run 18; hook-row-tag port 6; hook-claims-release-gate cost 2, parity 7.

## History
- [2026-12-29 05:36] (created) bug — Auto mode voids its review when a kit hook rewrites a shell call's input: 'a hook changed this call's input after auto mode reviewed it'…
