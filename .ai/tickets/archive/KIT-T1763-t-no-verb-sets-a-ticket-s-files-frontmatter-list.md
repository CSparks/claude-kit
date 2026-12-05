---
id: KIT-T1763
title: t: no verb sets a ticket's files: frontmatter list; the store-write gate refuses a hand edit, so a brief that says 'add the source files to
type: feature
status: done
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-04T23:57:36Z
updated: 2026-12-05T00:05:52Z
fixed_commit: c709044d
---

## Description
t: no verb sets a ticket's files: frontmatter list; the store-write gate refuses a hand edit, so a brief that says 'add the source files to the ticket's files list' cannot be done (GrooveGrid GG-T277, 2026-12-04). Wanted: t files <id> --add <path,...> | --remove <path,...>, stamping History.

kit-bug-shape: cap:feature:t-no-verb-sets-a-ticket-s-files-frontmatter-list:e54f153f
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built in c709044d: t files <id> <path...> [--add | --remove] (scripts/t/files.mjs); tested in scripts/t-files.test.mjs (4 passed).

## History
- [2026-12-04 23:57] (created) feature — t: no verb sets a ticket's files: frontmatter list; the store-write gate refuses a hand edit, so a brief that says 'add the source files to
- [2026-12-05 00:05] (status) todo → done
