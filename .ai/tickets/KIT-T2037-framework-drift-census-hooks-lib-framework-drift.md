---
id: KIT-T2037
title: framework-drift census (hooks/lib/framework-drift/safe-git.mjs, e53791a2): third review round, three holes: (1) a submodule's own config…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:48:37Z
updated: 2026-12-17T21:18:15Z
---

## Description
framework-drift census (hooks/lib/framework-drift/safe-git.mjs, e53791a2): third review round, three holes: (1) a submodule's own config is not checked, so status or diff recursing into a submodule can run its drivers; (2) a checkout whose git dir lacks HEAD, objects and refs, or a missing config, is treated as verified and git can fall back to a parent repository; (3) the gitdir and commondir file parsers read whitespace differently from git, so the checked path can differ from the path git uses. Suggested: ignore submodules in every call, set GIT_CEILING_DIRECTORIES and an explicit GIT_DIR, ask git for the resolved dirs (automated security review 2026-12-17, high; held for Chris's decision on capping this loop)

kit-bug-shape: cap:bug:framework-drift-census-hooks-lib-framework-drift:5b96b9b5
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Git runs only in registered framework checkouts; any other name-matched folder is listed not read and never run

## Plan
1.

## Notes
Closed by design per Chris ("Close it by design"): git runs only in registered framework checkouts (a registered project, or the framework submodule folder of one; the session project is registered at session start); any other name-matched folder is listed not read and git never runs in it, so submodule configs, a missing config and gitdir parsing no longer matter there. Replaces the config allowlist from KIT-T2036 (file removed). Registered checkouts keep: fsmonitor off, empty hooks folder, plus ignored submodules, GIT_CEILING_DIRECTORIES at the parent, no inherited GIT_* variables, gitdir-inside-parent check. Residual by design: a registered checkout with a filter or textconv driver in its own config can run it (registered means trusted). Real machine now: 8 folders not read, among them D:/dev/rapid-game-refactor (not a registered project); registering it makes the census read it. Tests: framework-drift-hostile 24, framework-drift 24, framework-drift-stop 9, orient-framework-drift 6.

## History
- [2026-12-17 19:48] (created) bug — framework-drift census (hooks/lib/framework-drift/safe-git.mjs, e53791a2): third review round, three holes: (1) a submodule's own config…
- [2026-12-17 21:17] (comment) criterion added: Git runs only in registered framework checkouts; any other name-matched folder is listed not read and never run
- [2026-12-17 21:17] (comment) ticked: Git runs only in registered framework checkouts; any other name-matched folder is listed not read and never run
- [2026-12-17 21:18] (status) todo → review
