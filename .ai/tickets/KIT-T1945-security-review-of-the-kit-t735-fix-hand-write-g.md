---
id: KIT-T1945
title: Security review of the KIT-T735 fix: hand-write gate can be bypassed.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T04:02:20Z
updated: 2026-12-15T04:19:54Z
---

## Description
Security review of the KIT-T735 fix: hand-write gate can be bypassed. (1) hooks/lib/codex-writes.mjs accepts rollout evidence the judged command itself could forge; (2) hooks/hand-write-detect.mjs waits for Codex past the hook time budget, so a killed hook fails open without recording the candidates

kit-bug-shape: cap:bug:security-review-of-the-kit-t735-fix-hand-write-g:2bc4f76b
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Both fixed in 0263eb2b, runtime 0263eb2b, pushed. (1) A Codex record silences the block only: the excused file stays in the hand-write ledger, so a forged record buys no commit. (2) Candidates are ledgered before any wait, a flag is withdrawn only on a Claude tool proof, a restore or a rename, and both waits share one deadline 4 s inside the hook limit. hooks/hand-write-codex-writes.test.mjs 24 passed (4 new cases failed before the fix); hand-write-detect 90, restore 29, last-tool-write 6, incomplete 5, edit-sequences 14 passed.

Second review finding, both fixed: (1) the hand-write ledger is now an append-only record with no cap, so later flags evict nothing and there is no overflow to drop; a state file an older hook version wrote is still read. (2) each call owns its flags and withdraws only those; commit is refused while any flag stands; every changed file is flagged before any wait. New hooks/hand-write-ledger.test.mjs 9 passed (4 failed before); Codex writer cases 24, detector 90, restore 29, edit sequences 14, last tool write 6, incomplete 5 passed. The detector test file now runs close to or past 170 s.

Cost of flagging before the waits, not weakened: a hook ended at its time limit while waiting leaves every changed file flagged, including one another agent saved through Edit just before the flag, since a confirmation older than the flag lapses nothing. The commit is then refused until the file is re-saved. Latest hashes: 1aee3c6b, 0263eb2b, 3932f580; later commits in this checkout are 0658489d (reply shape) and ticket records. Not checked: whether a judged command can delete the ledger record itself. A hook ended before the tree comparison finishes still fails open.

Closing the two leftovers. (1) Codex-excused file: the flag now carries a label (never an excuse), and the block note and the commit refusal take their remedy from one function: leave a Codex file out of the commit and commit your own paths by name, or re-save it through Edit or Write to take it over; the refusal no longer calls it a shell write. Late-record case (record up to 27 s after the call, hook limit 15 s): cannot be waited for, so that file is still blamed; the remedy text above is its way out. (2) Ended at its limit: measured on road-generator at rest, the Pre snapshot takes about 1.7 s and the Post comparison 1.4 to 1.7 s, so the old kill lines were the 30 s settle waits (now under one deadline), not the comparison. The launcher now refuses for this hook only: before the call it exits 2 so the call does not run; after it, the call goes to the ledger as unjudged and commit-gate holds every source file changed since that call snapshot until Edit or Write re-saves it; an inert command is let through; every other hook still fails open (compat-run-limit pins it). Tests: hand-write-timeout 11, codex writes 27, ledger 9, detector 90, compat-run-limit 14, compat-run 12, compat-launcher 9, commit-gate 42, riders 17, restore 29, edit sequences 14, last tool write 6, shell attribution 73 passed. Not covered: PostToolUseFailure is not wired for hand-write-detect, so whether a shell call that exits non-zero after writing source is checked is not checked. The Pre snapshot is capped at 5000 dirty entries (claude-kit itself sits at the cap).

Regression and third security review, fixed. Cause of the regression: every call took the tree snapshot, and a stalled scan (one measured 36 s on road-generator right after a test run; at rest 1.3 s: status 0.2 s, ignore scan 1.0 s) passed the 15 s limit, so the new fail-closed path refused readers too. Fix: (a) Pre takes no snapshot of a call that cannot write (readers, kit verbs including gate-strictness now, builds): Pre of gate-strictness and cap measured 150 to 460 ms; (b) the check has the long hook limit, so one stalled scan is no refusal; a call that can write is still refused if it ends at the limit. Review findings: (1) the launcher now finds the repo as the hook does (the command own directory), test with a cd into another repo; (2) a snapshot left with no Post, older than 11 minutes (no call can still be running), counts as an unjudged call, so the commit gate learns of calls the launcher could not name, and a failed call is covered too; the no-payload message no longer advises a rerun; (3) the ledger entry stores the verdict only, never the command, and turn state dirs are created 0700 and files 0600 (not checked on Windows). Not done: the snapshot of a call that can write still walks the whole tree (about 1.3 s at rest); the 5000 entry cap is unchanged.

Fourth review and the leftover-snapshot finding, folded in. (1) A clear no longer excuses an unjudged call: a snapshot younger than any call can run holds what changed since it until a tool write confirms the content on disk; an older one (or one the launcher noted) is compared once at commit, its changes become ordinary flags with their own label, and the snapshot is dropped. (2) A young leftover snapshot is compared at commit, not ignored. Measured first: 5035 left-behind snapshots in the live turn state (1061 for one session) because a failed call fires only the failure event, which this hook was not wired to; the hook is now wired to it (new sessions; open sessions keep their old wiring), and one shared tree comparison serves any number of snapshots (60 settle inside the test budget). (3) kit-led: gate-strictness is a bare-name verb in inert-command only, node scripts count only by their resolved published-runtime path (the script list grew to t, cap, rem, q, asked, code-graph, gate-strictness, index-tickets, triage), both verb branches refuse a redirect into source; one detector control now expects a project t.mjs to be blamed. (4) Turn state: per-user folder on systems with a user id, lstat after mkdir, a link or a folder of another owner is neither read nor written; Windows has no owner test (no user id there). Also: claims-stamp now takes the folder from turn-state instead of repeating its path. A gate misfire met on the way: claims-release-gate refused a q search that only mentioned claims (ticketed as KIT-T1949).

Fifth review, folded in. (1) A left-behind snapshot is dropped only after a real comparison saved its flags: a comparison that cannot run (git failed) keeps the snapshot and holds the commit source files meanwhile; a snapshot that never captured a tree flags the commit source files in the ledger (held until each is re-saved) and goes. (2) Pre stamps every snapshot it takes as a write-capable call; an old snapshot with no stamp is a reader call from before Pre skipped them, holds nothing and is dropped (those never held anything before KIT-T1948). (3) inert-command: a kit verb (t, cap, rem, q, asked, gate-strictness) counts only as the bare word as typed, no path, no .mjs name, never redirected into source; node scripts only by their resolved runtime path; code-graph is out of both lists (it writes with --out). The write scan keeps its own list (kit-led). (4) claims stamp: uses the verified private state folder (exported privateStateDir), makes its folder 0700 and files 0600, refuses when the folder is a link or another owner (no stamp issued). (5) hooks.json: hand-write-detect wirings carry timeout 150 s, above the launcher limit of 120 s, so the launcher refusal comes first, never the harness cancel; a test pins it. Known limits: the snapshot still walks the whole tree for write-capable calls; the regression was not reproduced under build load and the one 36 s Pre stall is undiagnosed; a late Post can wait up to 30 s plus 8 s; modes are untested on Windows; the earlier note that the late Codex record cannot be waited for inside 15 s is stale, the limit is 120 s.

## History
- [2026-12-15 04:02] (created) bug — Security review of the KIT-T735 fix: hand-write gate can be bypassed.
- [2026-12-15 04:18] (landed) 0263eb2b hand-write-detect: a Codex record silences the block only, and every wait shares one deadline (implements KIT-T1945, KIT
- [2026-12-15 04:19] (status) todo → review
- [2026-12-15 04:29] (landed) 3932f580 hand-write ledger: append-only, no cap, and each call owns its flags (implements KIT-T1945)
- [2026-12-15 06:38] (landed) 962762f5 hand-write-detect ended at its limit refuses; one remedy for a Codex-excused file (implements KIT-T1945, KIT-T735)
- [2026-12-15 06:55] (landed) 1eeeab5a hand-write-detect: no snapshot for a call that cannot write, long limit, launcher and ledger hardened (implements KIT-T1
- [2026-12-15 07:19] (landed) dd115dfd hand-write ledger settles left-behind calls once, failed calls are judged, kit verbs by name or runtime path, private tu
