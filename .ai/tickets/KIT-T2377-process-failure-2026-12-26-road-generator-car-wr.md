---
id: KIT-T2377
title: process failure 2026-12-26 road-generator car writer: ran the framework's push check script with --help in a search call without the build…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:47:57Z
updated: 2026-12-26T05:00:33Z
---

## Description
process failure 2026-12-26 road-generator car writer: ran the framework's push check script with --help in a search call without the build prefix; the script can start builds, refused before it ran. Prevention: the script answers --help without building, and the refusal names the read-only way to see its rules

kit-bug-shape: cap:bug:process-failure-2026-12-26-road-generator-car-wr:a76e7b8d
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Kit half fixed in eaf63600: a refused script call given --help now says the script can start a build and to read it with the Read tool. The other half (the push check script answering --help without building) is in the framework repo, not the kit.

## History
- [2026-12-26 02:47] (created) bug — process failure 2026-12-26 road-generator car writer: ran the framework's push check script with --help in a search call without the build…
- [2026-12-26 04:58] (landed) eaf63600 Help on builds needs no build prefix; a refused script help call names the Read tool (implements KIT-T2359, KIT-T2377)
- [2026-12-26 05:00] (status) todo → review
