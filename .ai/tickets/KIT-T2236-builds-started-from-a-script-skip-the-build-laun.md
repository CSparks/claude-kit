---
id: KIT-T2236
title: Builds started from a script skip the build launcher: build-wrap puts the shims on PATH only when the command text names cargo, so bash…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: [hooks/lib/build-scripts.mjs, hooks/lib/build-wrap.mjs, hooks/build-wrap.mjs, hooks/row-tag.mjs, hooks/build-wrap-script.test.mjs]
supersedes:
superseded_by:
created: 2026-12-24T06:39:47Z
updated: 2026-12-24T07:18:00Z
---

## Description
Builds started from a script skip the build launcher: build-wrap puts the shims on PATH only when the command text names cargo, so bash some-script.sh that runs cargo reaches ~/.cargo/bin/cargo directly. Seen 2026-12-24: cargo and 14 rustc ran at normal priority 8, with no build-budget hold, no core limit and no clean guard. Runtime 5cff44a2, Bash tool on Windows. Fix direction: have the shims first on PATH for every shell command, or detect a script whose text runs cargo. This leaves KIT-T2214 (low priority) and KIT-T2222 (clean guard) open to bypass

kit-bug-shape: cap:bug:builds-started-from-a-script-skip-the-build-laun:b054e957
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in a3a08739 and 2cfcfb7a. The wrapper now reads the scripts a command runs (shell, batch, PowerShell, npm/pnpm/yarn, node/python calls that go through a shell) and builds typed behind time, env, nice or timeout, and asks for the shim prefix as for a plain cargo call. Shims are not put on PATH for every call: a foreground call is never rewritten (KIT-T1924); a session-start env file was not checked. Not covered: on Windows a program starting cargo without a shell (node spawn with or without a variable name, python list form, make, just) finds cargo.exe past the shims, seen in stiletto-2349 scripts/convert-asset.mjs; cargo by full path or through a variable; a script written in the same call; imported modules; git hooks; dependency install scripts. Tests: build-wrap-script, build-wrap and write-batch files against a stub cargo; panel-rows 30/30; committed tree 22/22; on old code 6 of the 7 new tests fail.

## History
- [2026-12-24 06:39] (created) bug — Builds started from a script skip the build launcher: build-wrap puts the shims on PATH only when the command text names cargo, so bash…
- [2026-12-24 06:59] (landed) a3a08739 A build started from a script goes through the build shims: the wrapper reads the scripts a command runs (implements KIT
- [2026-12-24 07:14] (landed) 2cfcfb7a A build typed behind time, env, nice or timeout is wrapped too (implements KIT-T2236)
- [2026-12-24 07:17] (files) set 5 paths, list now 5
- [2026-12-24 07:18] (status) todo → review
