---
id: KIT-T2451
title: Process failure (RG-T482 agent): repo source edited by a python heredoc instead of Edit/Write.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T19:06:22Z
updated: 2026-12-27T19:06:22Z
---

## Description
Process failure (RG-T482 agent): repo source edited by a python heredoc instead of Edit/Write. Three own untracked files, rust/audio/rg-osc/src/formant/{source,breath,grains}.rs, were patched by 'python - <<E ... open(f,w)' in Bash; the write was not refused. Root cause: several small replacements batched for speed against the standing rule. Prevention to check: the shell-write gate should see an open(...,'w') in an inline interpreter script on a repo path.

kit-bug-shape: cap:bug:process-failure-rg-t482-agent-repo-source-edited:12b44e7e
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The after-run detector names this rewrite (rust/crates/hook-hand-write-detect/tests/heredoc.rs).

## Plan
1. Same cause and remaining work as KIT-T2455: no kit hook ran in that session.

## History
- [2026-12-27 19:06] (created) bug — Process failure (RG-T482 agent): repo source edited by a python heredoc instead of Edit/Write.
