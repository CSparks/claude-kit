---
id: KIT-T2390
title: Prevention, process failure (KIT-D190): the coordinator accepts a hand-back that ends on a queued run and leaves that agent's uncommitted…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T05:01:54Z
updated: 2026-12-26T05:07:15Z
---

## Description
Prevention, process failure (KIT-D190): the coordinator accepts a hand-back that ends on a queued run and leaves that agent's uncommitted framework files with nobody holding them, three times on 2026-12-25 (storefronts twice, light versions once). ROOT CAUSE: an agent may not wait, so it ends; nothing gives it build-free work or counts its queued run as holding its files. PREVENTION: framework-drift-stop and the nobody-holds notice should count files as held while the writer that ended has a run of its own queued or running that names their crate, and name them the moment that run ends.

kit-bug-shape: cap:bug:prevention-process-failure-kit-d190-the-coordina:5cf3618a
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in e9d6fdab: an ended writer (not cut off or told to hold) holds its files while a broker job in any lane's queue, or a detached run with status running, carries its agent id and names the file's crate (folder or package name); capped at 2 h of transcript silence like the named-build rule. The nobody-holds notice then names the files once with 'its run <id> ended: <verdict>'. Tests: hook-framework-drift-stop unowned (6), in_progress (8), hook-landed-notice unowned_at_prompt (1). Not covered: files outside any Cargo crate, and a run that names no crate (a workspace-wide command).

## History
- [2026-12-26 05:01] (created) bug — Prevention, process failure (KIT-D190): the coordinator accepts a hand-back that ends on a queued run and leaves that agent's uncommitted…
- [2026-12-26 05:07] (landed) e9d6fdab An ended writer holds its files while its own run on their crate has no end (implements KIT-T2390)
- [2026-12-26 05:07] (status) todo → review
