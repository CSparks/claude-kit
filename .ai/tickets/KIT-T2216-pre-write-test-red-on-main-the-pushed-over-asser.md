---
id: KIT-T2216
title: pre-write test red on main: the pushed-over assertion matched the word already in the block triage footer
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T20:58:45Z
updated: 2026-12-23T21:48:40Z
---

## Description
<!-- what and why — fill in via Edit -->

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T1952
### comment #1 [2026-12-23 21:29] @claude
Cause: the test, not the check. It asserted stderr has no 'already', and the block triage footer says 'A refusal that already stopped the act'. It now asserts on the message's own words ('the file was already'). pre-write.test 80 passed.

## History
- [2026-12-23 20:58] (created) bug — pre-write test red on main: the pushed-over assertion matched the word already in the block triage footer
- [2026-12-23 21:29] (comment) @claude: Cause: the test, not the check. It asserted stderr has no 'already', and the block triage footer says 'A refusal that al (full comment #1 in ## Notes)
- [2026-12-23 21:46] (landed) 7aaecbf9 A writer can commit its own hunks of a shared file, and the red pre-write assertion reads the right words (implements KI
- [2026-12-23 21:48] (status) todo → review
