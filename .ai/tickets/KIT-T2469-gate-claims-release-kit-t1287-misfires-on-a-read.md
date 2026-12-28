---
id: KIT-T2469
title: gate claims-release (KIT-T1287) misfires on a read-only q search whose search text or path holds the release function's name: a subagent's…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T21:52:55Z
updated: 2026-12-28T00:25:49Z
---

## Description
gate claims-release (KIT-T1287) misfires on a read-only q search whose search text or path holds the release function's name: a subagent's 'q code' over kit source was refused as if it declared an agent dead. ROOT CAUSE to check: the gate matches words anywhere in the command line, not the verb of the claims program in command position. Seen 2026-12-27 about 21:58Z, claude-kit checkout, agent ab34b921742481174.

kit-bug-shape: cap:bug:gate-claims-release-kit-t1287-misfires-on-a-read:4a1fe5f9
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
## Cause and fix: the check looked for the name anywhere in the command

A search or a line-range read whose words held the claim-releasing function's name was judged as a call of it. The check now passes a command in which every step only reads (cd, cut, grep, head, tail, tr, wc) and nothing is written to a file, whatever words it searches for. Any step that can run code (node, a shell, a substitution, a here-document, a pipe into an interpreter) is judged as before.

Tests: hook-claims-release-gate --test parity (seven more refused forms, two more passing ones) and hooks/claims-release-verb.test.mjs, both runners, passed.

## History
- [2026-12-27 21:52] (created) bug — gate claims-release (KIT-T1287) misfires on a read-only q search whose search text or path holds the release function's name: a subagent's…
- [2026-12-28 00:25] (status) todo → review
