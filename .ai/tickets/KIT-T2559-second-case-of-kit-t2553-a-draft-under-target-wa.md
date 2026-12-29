---
id: KIT-T2559
title: second case of KIT-T2553: a draft under target/ was put into a source folder with a shell copy (cp a.rs src/...), found only after it had…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T09:48:45Z
updated: 2026-12-29T09:48:45Z
---

## Description
second case of KIT-T2553: a draft under target/ was put into a source folder with a shell copy (cp a.rs src/...), found only after it had run. Prevention wanted: refuse a cp or mv whose target is a source path BEFORE it runs, naming Write, as a heredoc or redirect already is.

kit-bug-shape: cap:bug:second-case-of-kit-t2553-a-draft-under-target-wa:8e57561d
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Why the shell: a1f661bc had drafted terraces.rs under target/ways/drafts while its build was queued, then copied the 8 KB draft into src/world/isles rather than retype it (2026-12-29 09:45:54). The after-call check did its job: it named the file, held it from a commit and said to re-save it, which the agent did at 09:48 with Write. A refusal before the copy is NOT built: KIT-D219 (his ruling) leaves shell writes to the after-the-call check and refuses before running only a short destructive list. Missing piece: the standing rule named heredoc and redirect, not copy. It now reads 'never node -e, heredoc, > or cp on a repo path (target/ apart)' (rule block and 20 agent definitions); rule-block 43 passed, sync 12 passed. Nothing loosened.

## History
- [2026-12-29 09:48] (created) bug — second case of KIT-T2553: a draft under target/ was put into a source folder with a shell copy (cp a.rs src/...), found only after it had…
