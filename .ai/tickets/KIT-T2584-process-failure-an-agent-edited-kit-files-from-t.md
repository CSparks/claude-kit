---
id: KIT-T2584
title: Process failure: an agent edited kit files from the shell (a python heredoc over six kit-q sources, sed -i on scripts/bin-runtime.test.mjs…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T18:11:48Z
updated: 2026-12-29T18:11:48Z
---

## Description
Process failure: an agent edited kit files from the shell (a python heredoc over six kit-q sources, sed -i on scripts/bin-runtime.test.mjs and on the KIT-T2574 ticket), read repo files with cat, sed and grep, and once ran the whole module test set of the kit-q crate without approval. Root cause: the session ran with the kit hooks off (the hook service never heard from it), so no gate refused it, and the notice for that prints a text but stops no writer. Prevention to build: a session without hooks gets no writer agents, or q and t refuse to go on in it.

kit-bug-shape: cap:bug:process-failure-an-agent-edited-kit-files-from-t:dee8e012
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 18:11] (created) bug — Process failure: an agent edited kit files from the shell (a python heredoc over six kit-q sources, sed -i on scripts/bin-runtime.test.mjs…
- [2026-12-29 18:50] (comment) @claude: q gates agent refuses in a session the hook service never heard from (rust/crates/kit-q/src/gates.rs), and the notice of (full comment #1 in ## Notes)
### comment #1 [2026-12-29 18:50] @claude
q gates agent refuses in a session the hook service never heard from (rust/crates/kit-q/src/gates.rs), and the notice of q, t and cap tells the session to start no writer and a writer to change nothing. Nothing in the environment tells a writer agent from its coordinator, so a writer started anyway is told, not stopped. Refusing git commit from such a session would stop it, and would stop every other session without hooks too: not built.
