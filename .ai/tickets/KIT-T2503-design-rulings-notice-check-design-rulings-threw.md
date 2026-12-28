---
id: KIT-T2503
title: design-rulings-notice check design-rulings threw and was skipped
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T02:39:45Z
updated: 2026-12-28T02:39:45Z
---

## Description
design-rulings-notice check design-rulings threw and was skipped. What it said may quote a command, so it is not in this public ticket: see failures.jsonl in the hook service's folder on that machine.

kit-bug-shape: gate-check-error:design-rulings-notice:design-rulings
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: marblequest's rapid-game submodule holds .ai/decisions with no config.yml, so it has no project key; the store search picks it because it has decisions, and the database holds no project named by an empty key, so every design message threw. The keyed store of rapid-game does not exist either (the registered checkout, road-generator/rapid-game, has no config.yml), so its one decision cannot be searched by this check. Fix: a folder with no project key that was never read as a project holds nothing to search (hook-dispatch-rules store_docs); a keyless store the database did read is still searched. Test: hook-riders --test design_rulings, failed with the live message before the fix.

Live, 2026-12-28 (reported by the coordinator): the prompt that carried the hand-back report showed no 'could not check' line, where the ones before it did. Correction to the earlier note: rapid-game does have a keyed store, D:/dev/claude-kit-data/projects/rapid-game (key RG); the framework-folder search passed it over. Filed as its own ticket.

## History
- [2026-12-28 02:39] (created) bug — design-rulings-notice check design-rulings threw and was skipped
- [2026-12-28 02:52] (comment) seen again in rapid-game: design-rulings-notice check design-rulings threw and was skipped. What it said may quote a command, so it is not in this public ticket: see failures.jsonl in the hook service's folder on that machine.
- [2026-12-28 04:56] (comment) seen again in marblequest: design-rulings-notice check design-rulings threw and was skipped. What it said may quote a command, so it is not in this public ticket: see failures.jsonl in the hook service's folder on that machine.
- [2026-12-28 15:16] (comment) seen again in road-generator: design-rulings-notice check design-rulings threw and was skipped. What it said may quote a command, so it is not in this public ticket: see failures.jsonl in the hook service's folder on that machine.
- [2026-12-28 22:26] (landed) 377451f3 A decision folder with no project key no longer stops the design-rulings check (implements KIT-T2503)
- [2026-12-28 22:28] (landed) 1d7926f8 Store: landing lines of the slow hand-back hook and the rulings check (implements KIT-T2386, KIT-T2503)
- [2026-12-28 22:36] (landed) cfb066f8 Store: landing lines of the hand-back hook and rulings check (implements KIT-T2386, KIT-T2503, KIT-T2510)
