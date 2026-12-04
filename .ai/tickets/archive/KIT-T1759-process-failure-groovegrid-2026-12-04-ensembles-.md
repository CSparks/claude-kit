---
id: KIT-T1759
title: process failure (groovegrid 2026-12-04): ensembles (GG-T278) were handed to Chris for UAT while GG-T277, a silent crash on the same drop pat
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-04T22:48:31Z
updated: 2026-12-04T22:52:49Z
fixed_commit: 0577b01e
---

## Description
process failure (groovegrid 2026-12-04): ensembles (GG-T278) were handed to Chris for UAT while GG-T277, a silent crash on the same drop path (kit drop -> SampleMachineBase::initialize with audio running), was open and its next test attack (machines rebuilt while the engine runs) never run; Chris hit the crash on his first ensemble drop. Root cause: no gate ties a UAT hand-off to open crash tickets on the code the feature reaches, and the drop tests built state only, never live machines under a running engine. Prevention wanted: the UAT receipt / landing gate lists open crash or high bug tickets whose files the landed commits touch, and blocks the hand-off until each is fixed or explicitly waived by the maintainer.

kit-bug-shape: cap:bug:process-failure-groovegrid-2026-12-04-ensembles-:a3237917
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built in 0577b01e: hooks/lib/open-bugs-reaching.mjs plus a check in hooks/land-alert.mjs. A landing is blocked while an open bug (priority high or critical, or "crash" in the title) names a source file or Name::member symbol that the landed commits changed; waiver tag [open-bug-waived: <id> "<his words>"]. Replay of GG-T277 against the ensemble commits (87a0a5d8, daf1a7ed, 78cd498a): NOT matched. Its text names only tests/test_KitDropInSongMode.cpp and SampleMachineBase::initialize, files: is empty, and the commits changed neither file; they reached the crash through the kit drop path, which no ticket text names. With a files: entry for src/ui/tracks/DrumKitDialogs.cpp it matches. So the gate catches crashes filed with their files, and a crash filed from the outside needs files: set by whoever triages it. Not covered: a hand-off in a later turn than the commits (the gate reads this turn landings).

## History
- [2026-12-04 22:48] (created) bug — process failure (groovegrid 2026-12-04): ensembles (GG-T278) were handed to Chris for UAT while GG-T277, a silent crash on the same drop pat
- [2026-12-04 22:52] (status) todo → done
