---
id: KIT-T1948
title: Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T06:40:05Z
updated: 2026-12-15T07:46:34Z
---

## Description
Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now refuses every non-inert shell call ('could not be checked ... did not run'), so a session cannot run even gate-strictness mark or cap while a rustc build runs; the claude-kit checkout also sits at the 5000-entry snapshot cap. Needs a snapshot that scales (git status based, or scoped to the call) and a fail-closed path that does not block calls that cannot write

kit-bug-shape: cap:bug:regression-from-the-kit-t735-t1945-hand-write-fi:306bdd6f
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Regression and third security review, fixed. Cause of the regression: every call took the tree snapshot, and a stalled scan (one measured 36 s on road-generator right after a test run; at rest 1.3 s: status 0.2 s, ignore scan 1.0 s) passed the 15 s limit, so the new fail-closed path refused readers too. Fix: (a) Pre takes no snapshot of a call that cannot write (readers, kit verbs including gate-strictness now, builds): Pre of gate-strictness and cap measured 150 to 460 ms; (b) the check has the long hook limit, so one stalled scan is no refusal; a call that can write is still refused if it ends at the limit. Review findings: (1) the launcher now finds the repo as the hook does (the command own directory), test with a cd into another repo; (2) a snapshot left with no Post, older than 11 minutes (no call can still be running), counts as an unjudged call, so the commit gate learns of calls the launcher could not name, and a failed call is covered too; the no-payload message no longer advises a rerun; (3) the ledger entry stores the verdict only, never the command, and turn state dirs are created 0700 and files 0600 (not checked on Windows). Not done: the snapshot of a call that can write still walks the whole tree (about 1.3 s at rest); the 5000 entry cap is unchanged.

Fourth review and the leftover-snapshot finding, folded in. (1) A clear no longer excuses an unjudged call: a snapshot younger than any call can run holds what changed since it until a tool write confirms the content on disk; an older one (or one the launcher noted) is compared once at commit, its changes become ordinary flags with their own label, and the snapshot is dropped. (2) A young leftover snapshot is compared at commit, not ignored. Measured first: 5035 left-behind snapshots in the live turn state (1061 for one session) because a failed call fires only the failure event, which this hook was not wired to; the hook is now wired to it (new sessions; open sessions keep their old wiring), and one shared tree comparison serves any number of snapshots (60 settle inside the test budget). (3) kit-led: gate-strictness is a bare-name verb in inert-command only, node scripts count only by their resolved published-runtime path (the script list grew to t, cap, rem, q, asked, code-graph, gate-strictness, index-tickets, triage), both verb branches refuse a redirect into source; one detector control now expects a project t.mjs to be blamed. (4) Turn state: per-user folder on systems with a user id, lstat after mkdir, a link or a folder of another owner is neither read nor written; Windows has no owner test (no user id there). Also: claims-stamp now takes the folder from turn-state instead of repeating its path. A gate misfire met on the way: claims-release-gate refused a q search that only mentioned claims (ticketed as KIT-T1949).

Fifth review, folded in. (1) A left-behind snapshot is dropped only after a real comparison saved its flags: a comparison that cannot run (git failed) keeps the snapshot and holds the commit source files meanwhile; a snapshot that never captured a tree flags the commit source files in the ledger (held until each is re-saved) and goes. (2) Pre stamps every snapshot it takes as a write-capable call; an old snapshot with no stamp is a reader call from before Pre skipped them, holds nothing and is dropped (those never held anything before KIT-T1948). (3) inert-command: a kit verb (t, cap, rem, q, asked, gate-strictness) counts only as the bare word as typed, no path, no .mjs name, never redirected into source; node scripts only by their resolved runtime path; code-graph is out of both lists (it writes with --out). The write scan keeps its own list (kit-led). (4) claims stamp: uses the verified private state folder (exported privateStateDir), makes its folder 0700 and files 0600, refuses when the folder is a link or another owner (no stamp issued). (5) hooks.json: hand-write-detect wirings carry timeout 150 s, above the launcher limit of 120 s, so the launcher refusal comes first, never the harness cancel; a test pins it. Known limits: the snapshot still walks the whole tree for write-capable calls; the regression was not reproduced under build load and the one 36 s Pre stall is undiagnosed; a late Post can wait up to 30 s plus 8 s; modes are untested on Windows; the earlier note that the late Codex record cannot be waited for inside 15 s is stale, the limit is 120 s.

Sixth review and advisor findings, folded in. (1) A snapshot that cannot be compared (git failed, or it never held a tree) is never dropped: it holds the source paths of every commit until a tool write confirmed after the call covers each (pre-write alone releases nothing); tests: a later commit of another file is held, a confirmed re-save releases only its file. (2) Pre refuses a call that can write when its snapshot cannot be read back from the state folder (link or another owner); a reader is let through. (3) kit-led (the write scan) now matches kit verbs by the bare word and kit scripts by resolved runtime path; before, a quoted redirect-looking argument given to a project file named t.mjs or q.mjs escaped the scan as data while the same given to node scratch.js did not (probed). (4) code-graph is inert unless a --out argument is present (it writes only via --out). Not checked / limits: the Claude Code harness default hook timeout and whether the failure-event payload carries the call id; open sessions keep the old wiring (no failure-event judging, no 150 s timeout) until restart; the thousands of old snapshots of other sessions are never swept; snapshots taken between the first two commits of this ticket are dropped once as unstamped; reader commands by path (such as ./cat) are still inert by basename, unchanged; the store-write-gate test case for t --help is red and unrelated to this diff (scripts/t.mjs is untouched); shell-attribution failed once under load from a parallel run and passed alone.

## History
- [2026-12-15 06:40] (created) bug — Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now…
- [2026-12-15 06:55] (landed) 1eeeab5a hand-write-detect: no snapshot for a call that cannot write, long limit, launcher and ledger hardened (implements KIT-T1
- [2026-12-15 07:19] (landed) dd115dfd hand-write ledger settles left-behind calls once, failed calls are judged, kit verbs by name or runtime path, private tu
- [2026-12-15 07:46] (landed) 29bcedbf hand-write: a snapshot goes only after a saved comparison, kit verbs by bare name, private claims stamp, harness timeout
- [2026-12-15 07:46] (status) todo → review
