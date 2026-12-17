---
id: KIT-T2028
title: KIT-T2025 part 5: one standing-rules line for the no-full-suite push ruling, beside the framework reconcile line
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:02:03Z
updated: 2026-12-17T19:02:03Z
parent: KIT-T2025
---

## Description
Part of KIT-T2025. Add one RULES line for KIT-D203 (a push never waits on a full suite; crate-map tests covering the files; no refusal for edits the push lacks; new functionality ships with its covering test). The block is 5912 of 6000 characters: shorten existing lines, never raise the cap; stop and report if it cannot fit.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] RULES carries one line for the no-full-suite push ruling beside the framework reconcile line, the block stays within 6000 characters with the cap unchanged, the 20 agent files are synced

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2025, KIT-T2023

Block 5997 of 6000, cap unchanged. Room made by dropping '(named test or file)' from the targeted-test rule, the parenthetical list of tag kinds from the tag rule (q gates agent names them). Tests: rule-block 40, sync-rule-block-agents 11, rules-start 18; --check reports 0 stale agents.

## History
- [2026-12-17 19:02] (created) feature — KIT-T2025 part 5: one standing-rules line for the no-full-suite push ruling, beside the framework reconcile line
- [2026-12-17 19:04] (comment) criterion added: RULES carries one line for the no-full-suite push ruling beside the framework reconcile line, the block stays within 6000 characters with the cap unchanged, the 20 agent files are synced
- [2026-12-17 19:04] (comment) ticked: RULES carries one line for the no-full-suite push ruling beside the framework reconcile line, the block stays within 6000 characters with the cap unchanged, the 20 agent files are synced
