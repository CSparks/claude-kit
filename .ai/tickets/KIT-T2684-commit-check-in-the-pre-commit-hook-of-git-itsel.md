---
id: KIT-T2684
title: Commit check in the pre-commit hook of git itself. Today the commit gate (hook-commit-gate) reads the shell line to learn which repository…
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T19:15:29Z
updated: 2026-12-31T19:15:29Z
---

## Description
Commit check in the pre-commit hook of git itself. Today the commit gate (hook-commit-gate) reads the shell line to learn which repository a commit is for and which files it takes. Four review rounds on 2026-12-31 each found new ways past that reading: the temp folder exception (command word from a variable, printf -v, redirections, HOME), then named_folder.rs (substitutions not read quote-aware, a glob or quoted value dropping the folder, braces and xargs round the git, --git-dir and GIT_DIR). A line of shell text cannot be judged safely; git knows its repository and the staged files whatever the line looked like. Wanted: the binding check runs in pre-commit (files, pins, coverage, docs, ids, evidence floor, hand-written and unchecked marks, files other writers hold) and in commit-msg (ticket citation, tags in the message), and the text gate stays only as early advice. What needs the command text and could not move: the warning on a tree-wide git add in the shared data repo when no commit follows (no git hook runs at an add); the staged-patch rule that the index is not written in the same command; tags typed in the command outside the message; who owns the message file given with -F, since git hands the hook only the text; the exemption that lets a plain commit by path leave out marked files, though pre-commit sees the same through its own index. Not from the text but from the tool call: which session and agent commits, which the hook would have to find another way. To settle: --no-verify skips the hook, so the text gate must refuse it; a repository without the hook wired is unchecked; each submodule needs its own wiring; the 5 minute and time limit rules. Do not build before Chris orders it.

kit-bug-shape: cap:feature:commit-check-in-the-pre-commit-hook-of-git-itsel:db7bee8a
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-31 19:15] (created) feature — Commit check in the pre-commit hook of git itself. Today the commit gate (hook-commit-gate) reads the shell line to learn which repository…
