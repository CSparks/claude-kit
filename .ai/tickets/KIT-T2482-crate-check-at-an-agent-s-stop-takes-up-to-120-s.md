---
id: KIT-T2482
title: crate-check at an agent's stop takes up to 120 s: one cargo metadata read for every build the agent ran
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T23:42:15Z
updated: 2026-12-27T23:42:36Z
---

## Description
crate-check at an agent's stop takes up to 120 s: one cargo metadata read for every build the agent ran

kit-bug-shape: cap:bug:crate-check-at-an-agent-s-stop-takes-up-to-120-s:67ae52a5
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
**Cause.** At each agent stop the check asked, for every build the agent had run (up to 80 a checkout), which crates it covered, and each answer was a full `cargo metadata` of the workspace: 2.7 s on road-generator and marblequest, 4.5 to 4.9 MB, the same document every time. Agent a953533f (88.5 s) had 25 such reads for one workspace.

**How often.** Of 575 agent stops on record 160 took over 5 s and 59 over 30 s, with up to 47 programs started. Three were cut off at the 120 s limit, so the check gave no answer there.

**Fix.** One read for each workspace an event (kit-broker `read_metadata`), one `git status` for each checkout an event, and no read at all when the recorded checks already cover every edit and no crate is marked broken: a run on record can only clear a crate, never condemn one. Nothing the check looks at is dropped.

Test: hook-crate-check `a_stop_reads_a_workspace_once_however_many_builds_the_agent_ran` (twelve runs, at most 4 programs); all 6 port tests and 13 of hook-file-rules pass. Live times to be read after the publish.

## History
- [2026-12-27 23:42] (created) bug — crate-check at an agent's stop takes up to 120 s: one cargo metadata read for every build the agent ran
- [2026-12-27 23:42] (status) todo → review
