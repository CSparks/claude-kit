---
id: KIT-T2402
title: commit gate (source-shell-write, hook-commit-gate parse.rs PLAIN_COMMIT): a subagent cannot commit its own files in a submodule while…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T07:11:35Z
updated: 2026-12-27T18:48:33Z
---

## Description
commit gate (source-shell-write, hook-commit-gate parse.rs PLAIN_COMMIT): a subagent cannot commit its own files in a submodule while another writer's files there are marked 'changed since a shell call the hand-write check could not finish'. The only form that leaves the marked files out is a bare 'git commit -F x -- <relative files>' run from inside the submodule, and a subagent's working directory is reset to the game root on every call, so 'git -C <dir> commit ... -- <files>' and 'cd <dir> && git commit ... -- <files>' are both held for ten files the commit does not take. Seen 2026-12-26 in road-generator/rapid-game by agent a35be2ef4eaf89c3e (33 own files, RDG-T228). Root cause: files_of_a_plain_commit accepts no -C and no leading cd. Fix: accept 'git -C <literal dir> commit' and 'cd <literal dir> && git commit' and resolve the paths from that directory.

kit-bug-shape: cap:bug:commit-gate-source-shell-write-hook-commit-gate-:cc182d87
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 065d021d under KIT-D235 (Chris: accept those forms). A `git commit … -- <files>` is read as naming its files also after `cd <folder> &&`, with `git -C <folder>`, and with its output piped into cat, cut, grep, head, tail or wc. The named files, the message and the repository the commit runs in are judged as before. Any other form (a second command, a variable, a glob, a substitution, a redirect to a file) still counts every marked file. Tests: hook-commit-gate parse (5 accepted, 18 refused forms), held_index 13, forms, folders, parity.

## History
- [2026-12-26 07:11] (created) bug — commit gate (source-shell-write, hook-commit-gate parse.rs PLAIN_COMMIT): a subagent cannot commit its own files in a submodule while…
- [2026-12-27 18:48] (status) todo → review
