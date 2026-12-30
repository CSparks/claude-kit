---
id: KIT-T2627
title: Routine usage of the kit processes should not open windows (other apps, games and what he asks to see are not covered)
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
The kit's own programs and page tests opened console windows and left Alt-Tab entries. His words: "Routine usage of teh kit processes should not open windows." It covers an agent's usage of the kit; it does not cover other apps, or something an agent opens for him or because he asked (KIT-D251).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ] Ordinary use opens no window, watched on the desktop: hooks, q, t, cap, builds, test runs, the service, publishes.
- [ ] The kit's own Rust programs start others only through one shared place that keeps the kit's console window away; a test of the kit's source fails otherwise and covers the live scripts and hooks too.
- [ ] The kit's page tests use no installed browser, and its scheduled job runs without a console window.
- [ ] A window of a game, an app, anything a project builds or runs, or something an agent opens because he asked is not hidden, blocked or flagged by the kit.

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

Done 2026-12-30:
- kit_base::start is the one place the Rust programs start others from; tests/starts.rs reads the kit's Rust and scripts and fails on another way, tests/windowless.rs proves the console has no window. The start of a program a project built (scripts/broker/test-exe-child.mjs) is left alone on purpose: hidden, a game would not show.
- The live scripts and hooks hide the window; the page tests use a headless browser build; schedule.mjs registers the sweep under conhost.exe --headless; local-agent starts its server hidden.
- Watched on the desktop: t, q, cap, claims, asked, rem, restore-tree, code-graph, builds, builds --run and cargo check, Rust and scripts, each started without a console, opened no window; the q.cmd launcher, two test files, two Rust test programs (one the publish tests) started with a hidden console opened none.
- Not watched: the hook service itself and a real publish.
- A test file or .cmd launcher started without any console does open windows: its children pass no windowsHide (about 860 calls in tests). Claude Code and builds --run give a hidden console, so ordinary use does not reach it.
Open: kit-publish/src/children.rs keeps its own hidden start (HIDES_ITSELF in tests/starts.rs) until that crate's owner moves it to kit_base::start. The sweep task installed on Chris's machine is still the old registration (node.exe directly, 3:30 at night); re-registering it is a change on his machine. rust/web-page/build starts cargo plainly; it is run by hand only.

## History
- [2026-12-30 17:44] (created) bug — there shouldn't be ANY windows: kit programs and page tests open windows and leave Alt-Tab entries
