---
id: KIT-T2356
title: hook shell-writes and 1 more in excess on PostToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T00:28:18Z
updated: 2026-12-26T00:28:18Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash.
Every hook's times: hook-service --times

shell-writes: 9 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-26T00:26:00.000Z: 2 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash. Slowest: 420 ms at 2026-12-26T00:26:46.262Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash); 418 ms at 2026-12-26T00:23:30.232Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, aeebc8d5c3c1d6343, Bash); 275 ms at 2026-12-26T00:28:16.030Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash).

hand-write-detect: 9 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-26T00:26:00.000Z: 2 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash. Slowest: 420 ms at 2026-12-26T00:26:46.262Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash); 418 ms at 2026-12-26T00:23:30.232Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, aeebc8d5c3c1d6343, Bash); 275 ms at 2026-12-26T00:28:16.030Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Bash).

kit-bug-shape: hook-excess:time:shell-writes
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Looked 2026-12-29 (hook times 12-27 17:49Z to 12-29 17:42Z, 16464 shell PostToolUse runs; build log for load). Not the builds' load: over 150 ms in 5.4% of runs with no build running, 2.5% with 9 or more cores building. Both hooks report the same time (16131 of 16464 within 5 ms): it is the one shared tree comparison (tree_changes::after). It follows the repository (road-generator session 14.3%, groundswell 13.7%, marblequest 2.4%) and the time since that session's last shell call (2.7% under 2 s, 16% past 60 s), so a cold comparison of a large tree is the likely cause. 664 of 698 slow runs started no program, so the time is inside the service. Which step inside the comparison is slow is not measured: the log has no times per step. Next: time the steps of tree_changes::after in road-generator after a pause.

Correction to the load finding: the build log holds only Rust-runner builds (today marblequest 1100, rapid-game 8), so 'no build' includes Node-runner builds, test runs and other load. What holds: not explained by Rust-runner builds; follows repository and idle time. The ticket's own 12-26 session is before the times read.

## History
- [2026-12-26 00:28] (created) bug — hook shell-writes and 1 more in excess on PostToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-27 07:28] (comment) @claude: @claude: looked, not profiled (builds were contended). Since 27 Dec 00:00 hand-write-detect: PostToolUse Bash 1004 runs  (full comment #1 in ## Notes)
### comment #1 [2026-12-27 07:28] @claude
@claude: looked, not profiled (builds were contended). Since 27 Dec 00:00 hand-write-detect: PostToolUse Bash 1004 runs p50 12 ms, p90 129 ms, max 2.9 s; PreToolUse Bash 1045 runs p50 0.4 ms, p90 91 ms, max 6.3 s; budget 150 ms. The check lists the tree with git, so disk load is one candidate; no cause proven.
- [2026-12-29 17:16] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Bash. Every hook's times: hook-service --tim
