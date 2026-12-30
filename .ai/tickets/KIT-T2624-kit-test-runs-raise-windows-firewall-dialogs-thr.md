---
id: KIT-T2624
title: Kit test runs raise Windows Firewall dialogs: three hook-service test programs listen on every address, each run under a new file name
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T15:15:56Z
updated: 2026-12-30T15:15:56Z
---

## Description
Chris, 2026-12-30: "Just saw mutiple windows firwall windows pop up for *bitrun.exe some in claude code. Are those all you? I denied them all."

**Do not run these until this is closed**, by name or as part of the hook-service crate:
- `door::keep::tests::a_stranger_at_the_port_is_told_from_an_empty_port_when_no_door_can_start` (rust/crates/hook-service/src/door/keep.rs)
- `no_other_program_gets_the_connections_while_the_door_lives` and `a_program_that_listens_on_every_address_does_not_keep_the_door_from_its_port` (tests/door.rs)
- `no_program_gets_the_port_of_a_killed_door_and_no_event_passes_unjudged` and `a_full_queue_overflows_to_no_other_program` (tests/door_dies.rs)

**Cause, proven from the firewall's own rule list (read 2026-12-30, nothing run):**
- Windows asks when a program it has no rule for listens on an address other than loopback. The rule list holds rules for `.kitrun-` copies of three programs only: `hook_service-*`, `door-*`, `door_dies-*`. Those are the three that listen on 0.0.0.0. Every other listener in rust/ is on 127.0.0.1.
- A rule belongs to one file path. The runner of a held `cargo test` (scripts/broker/test-exe-copy.mjs, named by rust/crates/kit-build/src/copy_runner.rs) gives each copy a new name, so an answer never covers the next run. Each denied copy left two block rules behind.

**Why the tests cannot simply move to 127.0.0.1:** they prove which listener Windows gives a connection to when another program really listens on every address (while the door lives, while it dies, with its queue full), and that such a program at an empty port is told from no program. Two listeners on loopback have no such difference. A socket that is bound to every address but does not listen gets no connection in any case, so it proves nothing of this.

**Choices (Chris decides):**
1. One small helper program, always at the same path, does the listening on every address, and the tests start it. It listens only when the firewall already has a rule for that path; without one the test fails and says so, and nothing asks. Keeps all that is proven. Costs one firewall rule per machine, which needs an administrator once. Recommended.
2. The five tests run only when asked for by name on a machine without that dialog. No rule needed; a change of the door is then no longer checked against such a program by the ordinary run.
3. Drop the listening on every address. No dialog; the proof is lost.

The block rules left by the denied copies do no harm. Removing them needs an administrator and is his to decide.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2574, KIT-T2386, KIT-T2411

## History
- [2026-12-30 15:15] (created) bug — Kit test runs raise Windows Firewall dialogs: three hook-service test programs listen on every address, each run under a new file name
