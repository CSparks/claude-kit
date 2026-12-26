---
id: KIT-T2412
title: query gate miss: read-only analyst-max (seam review 2026-12-26, session in D:/dev/groundswell, a repo with no .ai) read named files with…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T19:49:33Z
updated: 2026-12-26T19:49:33Z
---

## Description
query gate miss: read-only analyst-max (seam review 2026-12-26, session in D:/dev/groundswell, a repo with no .ai) read named files with sed -n, cat and piped head in Bash and none was refused; agent definition says to use Read. Root cause to find: gate inert or blind when the session repo has no .ai, or the read forms slip the one-file check (see KIT-T1606, KIT-T1657, KIT-T1753)

kit-bug-shape: cap:bug:query-gate-miss-read-only-analyst-max-seam-revie:ee06c468
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
### Findings (2026-12-26): the gate is not at fault; no hook runs in that Claude Code process
- The session's process (PID 25384, D:\dev\groundswell, `--plugin-dir D:\dev\claude-kit`) started 2026-12-25 06:28Z, while kit hooks were off (SESSION.md: "Kit hooks OFF by Chris's order") and before 87950924 (15:48Z) wired every event to the hook service. times.jsonl holds no row of its session 9dbe2f5e. `/clear` keeps the process, so it never loaded the new wiring, and loaded.mjs, part of that wiring, cannot warn.
- PID 22972 (D:\dev\GrooveGrid, started 06:29Z) has no row either. PIDs 29624 (marblequest) and 33028 (road-generator), started later, are served.
- The service refuses these reads after a `cd` from a repo with no .ai: rust/crates/hook-service/tests/read_after_cd.rs passed with no code change. Whole-file `cat`, and a read inside a repo with no .ai, pass by design.
- Cure for the two processes (maintainer's action): exit and `claude --resume`.
- Prevention: rust/crates/hook-riders/src/gates_off_notice.rs names to a served session each live Claude process that was prompted over 2 minutes ago and has sent no event; only prompts after its first run count. hooks/README.md has no row for it yet (the file held another writer's edits).

## History
- [2026-12-26 19:49] (created) bug — query gate miss: read-only analyst-max (seam review 2026-12-26, session in D:/dev/groundswell, a repo with no .ai) read named files with…
