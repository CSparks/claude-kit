---
id: KIT-T2526
title: publish race: every session is told the new kit copy did not take over (it holds no hook service) while the service of that same copy…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:05:50Z
updated: 2026-12-29T00:30:07Z
---

## Description
publish race: every session is told the new kit copy did not take over (it holds no hook service) while the service of that same copy answers. Seen 2026-12-29 00:05Z after publish 40c65e4f: refused.json and the notice in service.json named 40c65e4f although its bin/hook-service.exe exists. Likely the previous service saw the newer copy before its program was placed (order not checked). npm run service:restart cleared the notice

kit-bug-shape: cap:bug:publish-race-every-session-is-told-the-new-kit-c:a12ee29b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, not a race for files: a service that a publish started runs as current/bin/hook-service. When current moved to the next copy, its own path resolved into that copy, program_in found no program under the old root and refused the copy with "it holds no hook service". Order from the logs (local, 2026-12-28): 18:01:09 the previous publish started the service; 18:04:27 to 18:05:08 the next copy was built and renamed into place; 18:05:09 the publish restart started the new service; the old one refused in the same second (not logged to the second) and wrote its notice over the new lease; 18:05:44 a manual restart cleared it. Fixed in 2631caf0 (program named by the copy folder) and 72b48280 (no swap once another holds the lease). Evidence: swap test 11 passed, red before the fix; lifetime 3 passed. Published 3e343235: service answers, no notice; that hand-over was run by the previous copy, so it proves nothing either way. 2631caf0 also fixes read-ahead log lines sharing one line.

## History
- [2026-12-29 00:05] (created) bug — publish race: every session is told the new kit copy did not take over (it holds no hook service) while the service of that same copy…
- [2026-12-29 00:06] (landed) 36a0f5c3 Store: the supersede report's cause, the latest prompt times and a publish race (implements KIT-T2524, KIT-T2386, KIT-T2
- [2026-12-29 00:18] (landed) 2631caf0 Hand over to the next kit copy by its own folder, and read the capability table ahead (implements KIT-T2526, KIT-T2386)
- [2026-12-29 00:26] (landed) 72b48280 Leave the lease alone when the publish's own restart has already taken it (implements KIT-T2526)
- [2026-12-29 00:30] (status) todo → review
