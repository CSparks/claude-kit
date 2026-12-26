---
id: KIT-T2363
title: commit-foreign: a writer's own files lost their claim and its commit was refused as foreign (road-generator RDG-T228 near-buildings agent…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T01:36:00Z
updated: 2026-12-26T01:36:00Z
---

## Description
commit-foreign: a writer's own files lost their claim and its commit was refused as foreign (road-generator RDG-T228 near-buildings agent ae878f31c48fb895a, 2026-12-25); it had to commit by explicit path. Second fault same agent: source-shell-write marked its own files after an unfinished hook check (same shape as KIT-T2354)

kit-bug-shape: cap:bug:commit-foreign-a-writer-s-own-files-lost-their-c:171b09a3
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Second fault (own files marked after an unfinished hook check) was fixed in 8d6df32e. First fault, cause confirmed from the agent's transcript: it wrote the files at 19:40, handed back at 19:57, was resumed and committed at 01:14. A hand-back releases every claim of the agent (hook-agent-roster release_agent) and a claim also lapses after 2 h, so its own staged files read as claimed by nobody. No code: making the commit check accept a released claim as the same agent's would let through what it now refuses, which needs the maintainer. The refusal already names the way through (commit by path after --). Proposed fix if he wants it: keep released claims as 'own' for that session and agent, only for paths no live writer claims.

## History
- [2026-12-26 01:36] (created) bug — commit-foreign: a writer's own files lost their claim and its commit was refused as foreign (road-generator RDG-T228 near-buildings agent…
- [2026-12-26 01:53] (landed) 8d6df32e A shell call that could not be compared finds nothing by itself (implements KIT-T2365, KIT-T2354, KIT-T2363)
