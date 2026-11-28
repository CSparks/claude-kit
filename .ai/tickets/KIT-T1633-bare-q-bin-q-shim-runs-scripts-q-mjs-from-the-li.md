---
id: KIT-T1633
title: bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:50:13Z
updated: 2026-11-28T20:41:08Z
---

## Description
bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is live to every session between its edits: KIT-T1626 was code-index-query.mjs calling wholeHitTester for ~6 s (2026-11-28 19:04:10-19:04:16Z) before the Edit adding its import landed; any q call in that window exited 1. Wanted: shims run the published runtime (or the q server refuses to load a module whose imports do not resolve), so only a published, tested head answers

kit-bug-shape: cap:bug:bare-q-bin-q-shim-runs-scripts-q-mjs-from-the-li:c5fdb9d8
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Every bin/ shim (sh and .cmd) runs <runtime>/current/scripts/<script> when published, the checkout's copy under CLAUDE_KIT_LIVE=1 or with no runtime; scripts/bin-runtime.test.mjs passes through sh, cmd.exe and PowerShell

## Plan
1.

## Notes
Fix: every bin/ shim pair resolves CLAUDE_KIT_RUNTIME, else CLAUDE_HOME or ~/.claude + /claude-kit-runtime, then current/<script>; it runs that copy when the file exists and CLAUDE_KIT_LIVE is not 1, else the sibling checkout script (same precedence as hooks/compat-run.mjs). bin/build-shims are left alone: the build-wrap hook puts its own directory's build-shims on PATH, and the hook loads from the runtime. Tests: scripts/bin-runtime.test.mjs 74 passed (sh, cmd.exe, PowerShell bare name; every shim: runtime wins, live escape; q: exit code, no runtime, CLAUDE_HOME, user home). scripts/q-launcher.test.mjs 5 passed with CLAUDE_KIT_RUNTIME pointed at no runtime. hooks/build-write-hold.test.mjs exit 0. POSIX (macOS/Linux) not run; Git Bash sh only.

## History
- [2026-11-28 19:50] (created) bug — bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is
- [2026-11-28 20:40] (comment) criterion added: Every bin/ shim (sh and .cmd) runs <runtime>/current/scripts/<script> when published, the checkout's copy under CLAUDE_KIT_LIVE=1 or with no runtime; scripts/bin-runtime.test.mjs passes through sh, cmd.exe and PowerShell
- [2026-11-28 20:41] (comment) ticked: Every bin/ shim (sh and .cmd) runs <runtime>/current/scripts/<script> when published, the checkout's copy under CLAUDE_KIT_LIVE=1 or with no runtime; scripts/bin-runtime.test.mjs passes through sh, cmd.exe and PowerShell
- [2026-11-28 20:41] (status) todo → review
