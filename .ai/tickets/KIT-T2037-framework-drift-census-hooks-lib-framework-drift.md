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

Superseded in part by KIT-T2052 (f8ca356d): the config allowlist is back for every checkout, registered or not, so the residual above (a registered checkout with a filter driver can run it) is closed; a registered checkout that fails the allowlist is listed unverified, not read.

Review round five on the census (after the registered-only change aa2d8d2d and the allowlist restore f8ca356d) repeats two holes from this ticket: the gitdir and commondir parsers read whitespace differently from git, and a folder without HEAD, objects and refs falls back to git's own discovery (a bare-repo or parent repository). Fix to hand the kit agent: pass an explicit GIT_DIR and work tree equal to the checked paths, add safe.bareRepository=explicit, parse the dot-git file exactly (literal 'gitdir: ' prefix, strip only a trailing newline, refuse extra whitespace or lines), require HEAD, objects and refs. Folded into the open census work rather than a new ticket.

Round five (review of f8ca356d, two high holes): (1) .git file and commondir are now parsed exactly as git does (git-dir-check.mjs: literal "gitdir: " at offset 0, only a trailing CR/LF stripped, whitespace at either edge or a second line refused, .git never a symlink); (2) safeGit runs git only with GIT_DIR, GIT_COMMON_DIR and GIT_WORK_TREE equal to the checked paths and safe.bareRepository=explicit, and a git dir without HEAD, objects and refs is unverified, so git can never use a repository other than the one judged. Review rounds on this census: FIVE. Closed by construction: running repository-defined code through config (allowlist), which repository git uses (explicit GIT_DIR, GIT_COMMON_DIR and GIT_WORK_TREE from strictly parsed, structure-checked paths), who is trusted (registered project or real submodule only; any other folder is listed not read), environment redirection (every inherited GIT_* dropped), and hooks, fsmonitor, pager, submodule recursion (off on the command line). Not closed: the user and system git config and the git binary are trusted, and a checkout can change between the check and the run. Tests: framework-drift-gitdir 35, framework-drift-hostile 37, framework-drift 24, framework-drift-stop 9, orient-framework-drift 6, repo-config-check 21; real machine unchanged (6 read, 0 unverified, 9 not read).

## History
- [2026-12-17 19:48] (created) bug — framework-drift census (hooks/lib/framework-drift/safe-git.mjs, e53791a2): third review round, three holes: (1) a submodule's own config…
- [2026-12-17 21:17] (comment) criterion added: Git runs only in registered framework checkouts; any other name-matched folder is listed not read and never run
- [2026-12-17 21:17] (comment) ticked: Git runs only in registered framework checkouts; any other name-matched folder is listed not read and never run
- [2026-12-17 21:18] (status) todo → review
- [2026-12-17 21:19] (landed) aa2d8d2d framework drift census: git runs only in registered framework checkouts; any folder found only by its name is listed not
