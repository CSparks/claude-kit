---
id: KIT-T2248
title: A git discard typed right after a closed block passes the discard gate, and the walker judges a cut-off part as a whole command
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T08:12:23Z
updated: 2026-12-24T08:12:23Z
---

## Description
Two findings of the automated security review of a1390a20 (KIT-T2245), probed 2026-12-24 as text with C:/Users/Chris Sparks/AppData/Local/Temp/kit-audit/probe-group3.mjs. (1) 'if (echo a) { echo b } git reset --hard' gives walker=false and quote-blind=false on main and on runtime 5cff44a2: neither cuts at a closing brace. Pre-existing, and a plain line. The whole gate was not checked. (2) With 1000 or more groups before a padded reset, the reading budget cuts each part short and the walker returns no hit (walker=false); the quote-blind search still catches it when it runs. Expected: a part that was cut short is refused, never judged as complete.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2245, KIT-T2239, KIT-T2233

## History
- [2026-12-24 08:12] (created) bug — A git discard typed right after a closed block passes the discard gate, and the walker judges a cut-off part as a whole command
