---
id: KIT-T2526
title: publish race: every session is told the new kit copy did not take over (it holds no hook service) while the service of that same copy…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:05:50Z
updated: 2026-12-29T00:05:50Z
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

## History
- [2026-12-29 00:05] (created) bug — publish race: every session is told the new kit copy did not take over (it holds no hook service) while the service of that same copy…
