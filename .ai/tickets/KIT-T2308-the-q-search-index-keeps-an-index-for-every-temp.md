---
id: KIT-T2308
title: The q search index keeps an index for every temporary folder and grows without limit: 7.5 GB
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T04:14:40Z
updated: 2026-12-25T04:14:40Z
---

## Description
The q search index folder (~/.claude/cache/code-index) holds 7.5 GB in about 670 files, measured 2026-12-24:
- 588 files, 1.07 GB: temporary folders and test runs (kit-q-*, dbg-*, .verify-*), most of them gone. Nothing removes an index whose folder no longer exists, and tests write into the real cache.
- 14 files, 0.36 GB: old published kit versions.
- 64 files, 6.52 GB: projects. claude-kit alone is 1,872 MB for a repo of about 2,700 source files; road-generator, a larger one, is 448 MB. Cause not established.

Also seen: `code-graph --query` builds the whole map per question (7.9 s in claude-kit on a busy machine, over 100 s in road-generator) and was asked once in a week, against about 8,700 `q code` calls. The index has files, text and symbols, but no imports.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2064

Maintainer, on the clean-up of the search index: "Go ahead and write the clean up and make sure we're not caching temporary files."

Cause: auto_vacuum off and no VACUUM ever; target/ scratch indexed before 2026-12-17 left 416k of 457k pages free in the claude-kit index (1.7 of 1.87 GB); the full-text index was also never merged. Fix: code-index-sweep.mjs (detached daily from the q server; --dry-run lists), code-index-roots.mjs (no index for temp folders; CLAUDE_KIT_CODE_INDEX_DIR still indexes), untracked build/cache folders left out. Dry run 2026-12-24: 604 indexes, 1391 MB; the real delete runs after publish. Baseline red on committed code, unchanged: concern-check.test, hooks/index-redirect.test (8), q-server-windowshide.test (scripts/broker/test-exe-copy.mjs spawn).

Built in cd858bc9 and cdbb792d; published runtime does not have it yet. Shrink on copies, real past searches from transcripts, same copy before and after: client-rx-clinical 15.0 to 12.4 MB (12 searches, 0 differ), rapid-game-refactor 212.5 to 136.1 MB (22, 0), claude-kit 1785.7 to 88.2 MB (40, 0). Names-only dry run 2026-12-25: would remove 608 files, 1391.5 MB; keeps 65, 6314.2 MB (index-dry-run.txt beside build-brief-2.md). Real clean-up not run. A project-expiry rule is undecided: idle projects are listed only. A working-tree run wrote the real claude-kit index (write-ahead log, root row); nothing was deleted.

## History
- [2026-12-25 04:14] (created) bug — The q search index keeps an index for every temporary folder and grows without limit: 7.5 GB
