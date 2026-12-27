---
id: KIT-T2444
title: q: nothing forces a clean-room agent to type --clean-room; a gate should read [clean-room] in the brief and refuse its unswitched q calls,…
type: feature
status: review
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:21:40Z
updated: 2026-12-27T18:46:24Z
---

## Description
q: nothing forces a clean-room agent to type --clean-room; a gate should read [clean-room] in the brief and refuse its unswitched q calls, Read/Grep/code-graph and q fts rows on closed_paths (follow-up to KIT-T2440)

kit-bug-shape: cap:feature:q-nothing-forces-a-clean-room-agent-to-type-clea:d1a84100
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A subagent whose brief carries `[clean-room: <reason>]` is refused a `q code|sym|file|lines` call without `--clean-room`.
- [x] The same agent is refused `q fts`, `q similar` and `code-graph`.
- [x] It is refused a Read, Grep or shell read of a file in `closed_paths`, and a Grep of a directory.
- [x] Untagged agents, the main thread and a brief that only mentions clean room are unaffected.
- [x] `q gates agent` prints the tag.

## Plan
1. A Rust-only PreToolUse gate `clean-room-gate` (crate `hook-clean-room-gate`), with a failing test first.

## Notes
Shell coverage is literal: the gate catches a command that names a closed path as written, resolved from the call's
directory. Not caught: a second `cd`, a shell glob through a parent folder, `grep -r`/`rg`/`git grep` over a parent,
`git show <rev>`/`git diff`/`git log -p`, `find -exec`, `node -e`. The gate has not run against a live tagged agent.

## History
- [2026-12-27 18:21] (created) feature — q: nothing forces a clean-room agent to type --clean-room; a gate should read [clean-room] in the brief and refuse its unswitched q calls,…
- [2026-12-27 18:46] (status) todo → review
