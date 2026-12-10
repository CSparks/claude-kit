---
id: KIT-T1881
title: commit gate reads ANY quoted argument that mentions git as a command of its own: 'git add ... && git commit -- paths; t notes ID "...
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-10T02:48:11Z
updated: 2026-12-10T02:48:11Z
---

## Description
commit gate reads ANY quoted argument that mentions git as a command of its own: 'git add ... && git commit -- paths; t notes ID "... git add -- $P/... && git commit ..."' made sameCommandAdds (commit-files.mjs segmentAdds, the SHELL_STRING branch) parse the note text, read its unresolved $P add as a whole-tree add, and refuse the commit for 13110 'staged' paths and other tickets' closing transitions. Root cause: the nested-command branch is not limited to strings a shell actually runs (bash -c, sh -c, eval). Narrowing it is a loosening of a fail-closed read (RDG-D191) and needs the maintainer's approval

kit-bug-shape: cap:bug:commit-gate-reads-any-quoted-argument-that-menti:42cdeaa9
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same root cause in a second gate: the hook-entry-run check (hooks/lib/hook-entries, runs(), line 74) reads any token holding whitespace as a nested command, so a q code search and a t notes text that named the questionnaire gate's entry file were both refused as running a hook (seen twice on 2026-12-10 by the kit agent on KIT-T1888). The narrowing waiting on Chris (only bash -c, sh -c, eval and builds --run bodies are nested commands) would cover both gates.

## History
- [2026-12-10 02:48] (created) bug — commit gate reads ANY quoted argument that mentions git as a command of its own: 'git add ... && git commit -- paths; t notes ID "...
