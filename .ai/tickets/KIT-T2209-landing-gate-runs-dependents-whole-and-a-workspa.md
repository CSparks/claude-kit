---
id: KIT-T2209
title: Landing gate runs dependents whole and a workspace check, and five-minute bugs are still filed, against the commit-gate ruling
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T19:47:19Z
updated: 2026-12-23T19:47:19Z
---

## Description
Chris 2026-12-23: "The gate for a commit is passing an isolated test on only the affected items in the chain of what was changed."

Places in the kit that still go past that rule or enforce the withdrawn five-minute rule (read 2026-12-23 at b2bc1592):

1. scripts/broker/landgate.mjs:96-112 and 178-181: under `land_gate: affected` a landing adds `cargo test -p <dep>` with no filter for every workspace crate that depends on a touched one. scripts/broker/pipeline-config.mjs:77 has `dependents` on by default.
2. scripts/broker/landgate.mjs:179 and 181: the same mode runs the whole `affected.check` (Dirt Empire: `cargo check --workspace --all-targets`) on every landing, where `compileChecks` already narrows it to the touched crates.
3. scripts/broker/landgate.mjs:27: `affected.conformance` joins every landing that touches a .rs or .toml file, mapped or not.
4. scripts/broker/build-long-hold.mjs:30 and scripts/broker/run-queue-wait.mjs:37 file a kit bug for each build or queue wait past five minutes. The rule they enforce is withdrawn (KIT-D209).

Dirt Empire is the only project found with `land_gate: affected` (its .ai/config.yml:228). The broker daemon was not running when this was read.

Not in this ticket: the wait limits for agents, and the core-budget behaviour in build-grant.mjs that uses the same constant to schedule.

Acceptance:
- [ ] A landing under `land_gate: affected` compiles only the touched crates and runs only mapped or named tests
- [ ] No dependent crate's unfiltered test run and no fixed conformance run joins a landing
- [ ] No kit bug is filed for a build or a queue wait over five minutes
- [ ] The tests of the changed files pass, run by name

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ] The standing-rules line on commits names the affected items in the chain, added once the session now editing hooks/lib/rule-block.mjs has committed

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2051, KIT-T1057, KIT-T1862

Landed: land_gate affected compiles the touched crates only, runs mapped or job-named tests, no dependents run, conformance joins only when the change maps to its test target; long build and queue waits file nothing. Tests run by name, all green: the landgate files, no-implicit-tests, build-run, detached-run, run-queue-wait, suite files, gate-check, incremental, autopin-affected, framework-profile, config-edit. Open: submit precheck still checks the whole workspace (precheck.mjs); autopin names the whole check for pin-only jobs (autopin.mjs); land_gate check still runs the whole check for a path outside every crate; skills/new-poc/SKILL.md lines 46-48 still say conformance runs in every landing; a root manifest or lockfile change compiles nothing under affected; standing-rules criterion left to its owner.

## History
- [2026-12-23 19:47] (created) bug — Landing gate runs dependents whole and a workspace check, and five-minute bugs are still filed, against the commit-gate ruling
- [2026-12-23 19:47] (comment) criterion added: The standing-rules line on commits names the affected items in the chain, added once the session now editing hooks/lib/rule-block.mjs has committed
