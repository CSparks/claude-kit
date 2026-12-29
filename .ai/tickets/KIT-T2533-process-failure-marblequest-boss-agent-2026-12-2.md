---
id: KIT-T2533
title: process failure (MarbleQuest boss agent, 2026-12-29): eight new source files were linked with their mod lines in one batch without ever…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T05:38:25Z
updated: 2026-12-29T05:38:25Z
---

## Description
process failure (MarbleQuest boss agent, 2026-12-29): eight new source files were linked with their mod lines in one batch without ever having been compiled, so the shared crate was broken about 6 minutes for every other writer (private fn, missing derive import). Root cause: a file no mod line names is never compiled, and nothing lets a writer check it before linking. Prevention wanted: a check of a candidate edit set on a private copy (or a rule: link one new module, check, then the next), so a first compile never happens in the shared crate

kit-bug-shape: cap:bug:process-failure-marblequest-boss-agent-2026-12-2:98129890
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
One ordinary command exists: link the new module as `#[cfg(wip_<name>)] mod x;` and run `cargo rustc -p <crate> --lib --profile check -- --cfg wip_<name>`. Tried on a scratch crate: the plain check ignores the unlinked module (it warns of the unknown cfg), the private one reports its errors, and a plain check afterwards recompiled nothing. crate-check does not count `cargo rustc`, so a failing private check marks nothing and clears nothing (noted.rs). It is still a build: it queues and holds the sources. The runner shares only build, check, run and test. Not tried on MarbleQuest itself. The launch agent's way was a temporary test file in the game's tests folder that pulled the new files in by path.

Now said by the kit: the first time a writer creates a module file in an existing crate, the call's note gives that command (hook-broken-crate-notice). No waiting rule changed. The build-rules block is at its 720-character cap, so the text is not there.

2026-12-29: no JavaScript twin written. hooks/legacy/README.md says nothing runs the old scripts and a change there changes no session.

## History
- [2026-12-29 05:38] (created) bug — process failure (MarbleQuest boss agent, 2026-12-29): eight new source files were linked with their mod lines in one batch without ever…
- [2026-12-29 05:50] (landed) f7f6f483 A writer that creates a source file is told how to compile it before linking it (implements KIT-T2533)
