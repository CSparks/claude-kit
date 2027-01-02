---
id: KIT-T2737
title: Session start prints the first lines of SESSION.md, so a stale heading hides the newest CURRENT STATE entries: GrooveGrid 2027-01-01…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T05:45:02Z
updated: 2027-01-02T06:13:39Z
---

## Description
Session start prints the first lines of SESSION.md, so a stale heading hides the newest CURRENT STATE entries: GrooveGrid 2027-01-01 showed 'Updated: 2026-08-04 (Plaits interlude shipped)' while the entry of 2027-01-02 05:34 on line 12 held the live state. Root cause: orient takes the file's top lines and t session adds entries without renewing the heading; the file has grown to 406 lines. Fix: orient prints the newest dated entries first, t session renews the Updated line and keeps the file to one screen. Process failure beside it: the session searched the ticket, design note and session log without opening SESSION.md.

kit-bug-shape: cap:bug:session-start-prints-the-first-lines-of-session-:f1d96c5b
first seen in groovegrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed 37fd831b, published. Orientation prints newest dated entries first; t session renews Updated and moves entries past 8000 bytes to .ai/SESSION-ARCHIVE.md (not .session-backups, which is git-ignored and keeps only 20 files). Undated old sections are never moved, so GrooveGrid SESSION.md stays long below its entries. Legacy writer scripts/broker/land-anchor.mjs still uses t-session.mjs and does not renew Updated.

## History
- [2027-01-02 05:45] (created) bug — Session start prints the first lines of SESSION.md, so a stale heading hides the newest CURRENT STATE entries: GrooveGrid 2027-01-01…
- [2027-01-02 06:01] (landed) 37fd831b Session start prints the newest SESSION.md entries; t session renews Updated and rolls by size (implements KIT-T2737)
- [2027-01-02 06:13] (status) todo → review
