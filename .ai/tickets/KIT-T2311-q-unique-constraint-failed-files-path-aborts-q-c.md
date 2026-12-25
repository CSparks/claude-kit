---
id: KIT-T2311
title: q: 'UNIQUE constraint failed: files.path' aborts q code --dir <one file> when two agents index at once (seen 2026-12-25 in GrooveGrid on…
type: bug
status: superseded
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by: KIT-T2296
created: 2026-12-25T08:39:03Z
updated: 2026-12-25T08:55:41Z
---

## Description
q: 'UNIQUE constraint failed: files.path' aborts q code --dir <one file> when two agents index at once (seen 2026-12-25 in GrooveGrid on target/groundswell/wrapper/gs.txt); q should upsert the file row and answer

kit-bug-shape: cap:bug:q-unique-constraint-failed-files-path-aborts-q-c:6cd3ef75
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-25 08:39] (created) bug — q: 'UNIQUE constraint failed: files.path' aborts q code --dir <one file> when two agents index at once (seen 2026-12-25 in GrooveGrid on…
- [2026-12-25 08:55] (status) todo → superseded (by KIT-T2296)
- [2026-12-25 08:55] (comment) @claude: Duplicate of KIT-T2296: the same UNIQUE constraint failure on q code --dir <one file> while another agent works. The ind (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:55] @claude
Duplicate of KIT-T2296: the same UNIQUE constraint failure on q code --dir <one file> while another agent works. The index race fix for KIT-T2297 (49819a40) is not published yet and may cover both; whether it covers the --dir path was not checked.
- [2026-12-25 08:55] (status) superseded → superseded
