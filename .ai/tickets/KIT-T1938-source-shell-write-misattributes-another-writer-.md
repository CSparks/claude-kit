---
id: KIT-T1938
title: source-shell-write misattributes another writer's concurrent edit to a shell call: a subagent ran only ls, cp of target/debug/probe.exe…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-14T22:38:54Z
updated: 2026-12-22T15:29:14Z
---

## Description
source-shell-write misattributes another writer's concurrent edit to a shell call: a subagent ran only ls, cp of target/debug/probe.exe and the probe's 'assets' readout; crates/rdg-base/src/kind.rs (not touched by that agent, 51 lines added by another live writer) changed at 16:38:14 inside the call window and the PostToolUse hook told the agent to re-save it through Edit, which would mean taking over another writer's file. Root cause: the check diffs the tree before and after the call with no tie to the call's own writes or the per-file owner, so any concurrent writer's save inside a long call is charged to the caller. Prevention: credit only paths the command could write (its redirect targets, cp/mv destinations), or drop paths an Edit/Write from another session touched in that window.

kit-bug-shape: cap:bug:source-shell-write-misattributes-another-writer-:31ddcc65
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the command was ls && cp target/debug/probe.exe target/debug/probe-t210r4.exe && export RG_UNATTENDED=1 && timeout 160 ./target/debug/probe-t210r4.exe assets | tail -2, run from road-generator (transcript read). Every segment was already inert (ls, export, built exe, tail) except cp, which sits in no inert list, so the call was attributable and a source file another live writer saved during it was charged to it. Same snapshot scope as KIT-T1935; not the live-writer exemption (reverted by RDG-D191, not re-landed). Fix: a proven cp/mv with no landing on a source path is inert (inert-command.mjs copiesNoSource, shell-copy-target.mjs proven shapes). Tests hooks/hand-write-copy-landing.test.mjs, 13 pass.

Verified 2026-12-22 against committed HEAD (export of hooks and scripts, not the working tree): hand-write-copy-landing 22 passed, including the reported probe cp line. Fixed by 7a5d356f and 3b1288f0; no re-fix. The working tree holds another writer's uncommitted narrowing of the exemption (hooks/lib/copy-landing.mjs, inert-command.mjs, the test: 29 passed there), not landed by this run.

## History
- [2026-12-14 22:38] (created) bug — source-shell-write misattributes another writer's concurrent edit to a shell call: a subagent ran only ls, cp of target/debug/probe.exe…
- [2026-12-14 23:05] (landed) 7a5d356f hand-write-detect: a cp or mv whose every landing is no source path is inert, and a leading dot-source or call operator
- [2026-12-14 23:14] (landed) 3b1288f0 hand-write-detect: a cp or mv landing is judged where it really lands, symlinks and junctions followed (implements KIT-T
- [2026-12-22 15:29] (status) todo → review
