---
id: KIT-T2243
title: session-citations: a SESSION.md path written relative to a package folder (crates/x or crates/x/src) is reported missing though the file…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:33:48Z
updated: 2026-12-24T07:33:48Z
---

## Description
session-citations: a SESSION.md path written relative to a package folder (crates/x or crates/x/src) is reported missing though the file exists (marblequest 2026-12-24)

kit-bug-shape: cap:bug:session-citations-a-session-md-path-written-rela:cb9ec91c
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
No earlier open ticket covered it (KIT-T265, KIT-T379, KIT-T727, KIT-T926 are other shapes). Root cause: relative citations were resolved at the repo root only. Fix in hooks/session-citations.mjs: they also resolve from each tracked package folder (Cargo.toml, package.json) and its src. hooks/flush.mjs is untouched. Test: hooks/session-citations.test.mjs, 1 case failed before, 24 passed after. Read-only check on D:/dev/marblequest: 2 paths still reported, stream/chunk.rs (written from src/world, deeper than src) and synth/param.rs (not found by q file).

## History
- [2026-12-24 07:33] (created) bug — session-citations: a SESSION.md path written relative to a package folder (crates/x or crates/x/src) is reported missing though the file…
- [2026-12-24 07:35] (landed) 0a8ee257 A SESSION.md path written from a package folder or its src is not reported missing (implements KIT-T2243)
