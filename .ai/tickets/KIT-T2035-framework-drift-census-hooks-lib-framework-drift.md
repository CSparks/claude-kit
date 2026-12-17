---
id: KIT-T2035
title: framework-drift census (hooks/lib/framework-drift/discover.mjs, 61ce3131): it runs git inside every sibling folder whose name matches the…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:34:14Z
updated: 2026-12-17T19:34:14Z
---

## Description
framework-drift census (hooks/lib/framework-drift/discover.mjs, 61ce3131): it runs git inside every sibling folder whose name matches the framework name, so a repo's own config (core.fsmonitor, hooks path) can run a program at session start; run every census git call with core.fsmonitor and core.hooksPath turned off and ignore system config, and consider listing only registered checkouts (automated security review 2026-12-17, medium)

kit-bug-shape: cap:bug:framework-drift-census-hooks-lib-framework-drift:19cfe766
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The framework census never runs a program named by a found repository's config: fsmonitor off and hooks path emptied on every git call, an unverified .git (not a directory, or a gitdir pointer outside the checkout's parent) is listed and never run; a fixture sibling with core.fsmonitor writing a marker leaves no marker

## Plan
1.

## Notes
Fixed with 61ce3131's follow-up. Deviation from the brief, on evidence: GIT_CONFIG_NOSYSTEM=1 is NOT set. On Windows the system config carries core.autocrlf, so with it off every CRLF-converted file of a clone read as edited (a fresh clone showed a tracked edit). fsmonitor=false and hooksPath=<empty folder> are command-line -c flags, which outrank the repository's config. The empty folder is <cache dir>/empty-hooks (the gitignored .cache), not target/, because the published runtime has no target/. Residual: a filter or textconv driver named in a verified repo's own config is not switched off by any flag; the .git check (directory, or a gitdir pointer inside the parent) keeps a stray clone from being run, but a repository that passes it and carries a clean filter could still run it. Siblings with an unverified .git are listed unread. Tests: framework-drift 29 (fixture trap proven live by a plain git status making the marker), framework-drift-stop 9, orient-framework-drift 6.

## History
- [2026-12-17 19:34] (created) bug — framework-drift census (hooks/lib/framework-drift/discover.mjs, 61ce3131): it runs git inside every sibling folder whose name matches the…
- [2026-12-17 19:39] (comment) criterion added: The framework census never runs a program named by a found repository's config: fsmonitor off and hooks path emptied on every git call, an unverified .git (not a directory, or a gitdir pointer outside the checkout's parent) is listed and never run; a fixture sibling with core.fsmonitor writing a marker leaves no marker
- [2026-12-17 19:39] (comment) ticked: The framework census never runs a program named by a found repository's config: fsmonitor off and hooks path emptied on every git call, an unverified .git (not a directory, or a gitdir pointer outside the checkout's parent) is listed and never run; a fixture sibling with core.fsmonitor writing a marker leaves no marker
