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

## History
- [2026-12-15 04:02] (created) bug — Security review of the KIT-T735 fix: hand-write gate can be bypassed.
- [2026-12-15 04:18] (landed) 0263eb2b hand-write-detect: a Codex record silences the block only, and every wait shares one deadline (implements KIT-T1945, KIT
- [2026-12-15 04:19] (status) todo → review
- [2026-12-15 04:29] (landed) 3932f580 hand-write ledger: append-only, no cap, and each call owns its flags (implements KIT-T1945)
