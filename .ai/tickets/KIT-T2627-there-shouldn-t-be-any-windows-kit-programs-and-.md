---
id: KIT-T2627
title: there shouldn't be ANY windows: kit programs and page tests open windows and leave Alt-Tab entries
type: bug
status: todo
priority: critical
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T17:44:18Z
updated: 2026-12-30T17:44:18Z
---

## Description
<!-- what and why — fill in via Edit -->

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2574, KIT-T2624

Kit programs and test runs open windows on Chris's screen and leave entries in Alt-Tab.

Found 2026-12-30:
1. The Alt-Tab entries titled "claude-kit": page comparisons of agent a1f760a0832e5e069 drove the installed Edge with --headless=new, two pages titled claude-kit a run, and ended it with taskkill; 25 such runs left their profile folder in the temp folder. server/browser-dom.mjs does the same for the page tests. Edge hands its pages to Windows as Alt-Tab entries. Strong, not proven to the last step: a fresh run was not repeated and looked at in his picker.
2. Proven on this machine: a program that a detached Node process starts without windowsHide opens a whole Windows Terminal window; with it none.
3. The nightly task claude-kit-build-sweep starts node.exe directly in his session, which is a console window for as long as the sweep runs.
4. 44 process starts in the live scripts and hooks passed no windowsHide.

## History
- [2026-12-30 17:44] (created) bug — there shouldn't be ANY windows: kit programs and page tests open windows and leave Alt-Tab entries
