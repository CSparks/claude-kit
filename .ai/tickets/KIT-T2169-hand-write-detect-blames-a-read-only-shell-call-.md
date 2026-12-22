---
id: KIT-T2169
title: hand-write-detect blames a read-only shell call for a source file another writer saved while it ran: q code/q lines over shader files on…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T21:26:47Z
updated: 2026-12-22T21:26:47Z
---

## Description
hand-write-detect blames a read-only shell call for a source file another writer saved while it ran: q code/q lines over shader files on 2026-12-22 was reported as writing crates/road-generator/assets/meshes/ammunition/ammo_9mm.rhai, which this session never named. Root cause to confirm: files changed during the call are attributed to the call without checking that its commands can write or name the path.

kit-bug-shape: cap:bug:hand-write-detect-blames-a-read-only-shell-call-:9d3bf35d
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, checked with isInertCommand on HEAD and on the working tree: nvidia-smi is not a program the exemption knows. q code, q lines, git status and git diff --stat each judge inert, and adding nvidia-smi alone makes the whole line attributable, so every source file that changes during the call is blamed. Not fixed: the reader list is in hooks/lib/inert-command.mjs, which holds another writer uncommitted edits. Proposed change there, not tried: treat nvidia-smi as a reader only when the line redirects into no source file and every argument is a query form (--query-*=, --format=, --list-gpus, -L, -q, --query, -i N); -f, --filename and every other option stay attributable. Test: the reported line passes, nvidia-smi -f a.rs and nvidia-smi --gpu-reset stay flagged.

## History
- [2026-12-22 21:26] (created) bug — hand-write-detect blames a read-only shell call for a source file another writer saved while it ran: q code/q lines over shader files on…
