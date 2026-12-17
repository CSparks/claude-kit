---
id: KIT-T2031
title: source-shell-write hand-write-detect refuses ordinary read commands with 'check passed its time limit' under machine load (7 refusals in…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:17:33Z
updated: 2026-12-17T19:17:33Z
---

## Description
source-shell-write hand-write-detect refuses ordinary read commands with 'check passed its time limit' under machine load (7 refusals in one framework census on 2026-12-17: read pipelines, q fts, xargs sha256sum verify). Root cause: the detector's own time budget fails closed on a slow machine; a timeout in the checker must not refuse a read-only command

kit-bug-shape: cap:bug:source-shell-write-hand-write-detect-refuses-ord:f704cf3b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] When hand-write-detect is ended at its time limit, a line proven read-only (every piece an inert command, an xargs whose command is one, or a find with no write predicate, and no redirect other than fd duplication or the null device) is let through instead of refused; a line that may write stays refused

## Plan
1.

## Notes
Cause: compat-run ends hand-write-detect at its limit (120 s) and refuses unless isInertCommand accepts the line; a pipeline through xargs and a find are not in its reader lists, so a slow machine refused them. Fix: lib/read-only-line.mjs (readOnlyLine) judges the line piece by piece with the existing isInertCommand, unwraps xargs flags to judge its command, and passes a find only without -exec/-execdir/-ok/-okdir/-delete/-fprint*/-fls; any redirect other than 2>&1 or the null device, any unknown program, script, node -e, copy or powershell line stays refused. WHAT IT LOOSENS (for Chris): only the timeout refusal path of source-shell-write; at a time limit, such a line is no longer refused (before: refused as 'could not be checked'). The gate's normal check, the commit-time hand-write ledger and every non-timeout path are unchanged. Not done: a payload that never arrived (stdin unread) is still refused, as the command is unknown; the limit is not scaled with load. Not folded into KIT-T1954; KIT-T735 and KIT-T1945 untouched. Tests: hand-write-timeout 52 (4 read-only lines pass, 6 may-write lines refused at the forced 1500 ms limit).

## History
- [2026-12-17 19:17] (created) bug — source-shell-write hand-write-detect refuses ordinary read commands with 'check passed its time limit' under machine load (7 refusals in…
- [2026-12-17 19:51] (comment) criterion added: When hand-write-detect is ended at its time limit, a line proven read-only (every piece an inert command, an xargs whose command is one, or a find with no write predicate, and no redirect other than fd duplication or the null device) is let through instead of refused; a line that may write stays refused
- [2026-12-17 19:51] (comment) ticked: When hand-write-detect is ended at its time limit, a line proven read-only (every piece an inert command, an xargs whose command is one, or a find with no write predicate, and no redirect other than fd duplication or the null device) is let through instead of refused; a line that may write stays refused
