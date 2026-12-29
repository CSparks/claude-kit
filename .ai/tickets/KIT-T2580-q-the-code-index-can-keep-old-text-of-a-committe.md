---
id: KIT-T2580
title: q: the code index can keep old text of a committed file: hooks/legacy/progress-store.mjs in the claude-kit index holds the text and mtime…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T17:36:45Z
updated: 2026-12-29T17:36:45Z
---

## Description
q: the code index can keep old text of a committed file: hooks/legacy/progress-store.mjs in the claude-kit index holds the text and mtime of 2026-08-04 while the file on disk is of 2026-12-25; git calls it clean, so no refresh ever reads it again. A search misses its new lines. Seen 2026-12-29 by comparing index and disk: 1 of 6731 rows.

kit-bug-shape: cap:bug:q-the-code-index-can-keep-old-text-of-a-committe:df628b76
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 17:36] (created) bug — q: the code index can keep old text of a committed file: hooks/legacy/progress-store.mjs in the claude-kit index holds the text and mtime…
- [2026-12-29 18:21] (comment) @claude: Cause: the saved git state is taken before the files are read, so a file changed and put back in between is clean in the (full comment #1 in ## Notes)
### comment #1 [2026-12-29 18:21] @claude
Cause: the saved git state is taken before the files are read, so a file changed and put back in between is clean in the state while the index holds its other text, and no later run looks at it. Fixed in rust/crates/kit-q/src/index (states.rs, store.rs), test tests/stale_text.rs. The .mjs index code, now used for few patterns, keeps the hole; the daily look at every file clears what it leaves.
