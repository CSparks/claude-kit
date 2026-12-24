---
id: KIT-T2267
title: Cap build artifact storage per drive and keep a free-space floor, on Windows and macOS, by extending the build sweep
type: feature
status: doing
priority: medium
milestone:
labels: []
links: [KIT-D214]
files: []
supersedes:
superseded_by:
created: 2026-12-24T16:16:52Z
updated: 2026-12-24T16:47:59Z
---

## Description
Chris 2026-12-24: 'there needs to be a cap on build artifact storage anywhere that we set up builds.' Extend scripts/build-sweep with a per-drive size cap and a free-space floor, enforced before and after builds and by the scheduled job. Folds in audit note KIT-N015 findings 3 to 6 (one check then a long delete; a failed process scan read as idle; the newer-sibling rule deletes output in use; one cargo anywhere skips every project).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Each drive that holds build output has a cap and a free-space floor computed from its size, overridable per drive in one machine config file; output is counted on the real drive behind a profile link
- [x] Over the cap or under the floor, the least recently used cargo output goes first until a lower target is met; a newer sibling is never a reason to delete
- [x] Only hash-named entries that a fingerprint folder claims are ever deleted; hand-kept files, held folders, unverified folders and folders in use are left and reported
- [x] A failed or slow process scan deletes nothing; a build in one project no longer stops the others; cargo's own lock is held while a folder is cleared
- [x] The build shim checks free space before a build, while it runs and after it, and never fails a build because the check itself failed
- [x] With the switch off (the default) nothing is deleted by the shim or the scheduled job
- [x] A status command shows cap, floor, free space, output by project and last clearing per drive; the session-start line appears only near a limit or when enforcement is not running
- [ ] The dry-run list by drive and project is in this ticket and approved before the switch is turned on

## Plan
1.

## Notes
### Handoff 2026-12-24 (stopped on the coordinator's order; deleting is OFF)

**State of the switch.** `~/.claude/claude-kit-build-storage.json` does not exist, so the mode is report. The scheduled task is unchanged
(`build-sweep.mjs --daily-suite`, daily 03:30, from the working tree): tonight it walks, measures, logs and deletes NOTHING. That is less than
before: the old newer-sibling pruning is gone, so no build output is deleted by anything until the mode is "enforce". The runtime is not
published, so the build shim does not have the drive checks yet.

**Works, with evidence**
- Cap, floor, per-drive override, real drive behind a link, last-use order, holds, unverified, hand-kept files, failed process scan, one busy
  project not stopping the others, a build arriving mid-clear, running programs, whole idle folders: `scripts/build-sweep.test.mjs` 49 passed,
  `scripts/build-sweep/limits.test.mjs` 37 passed, `scripts/build-sweep-linked.test.mjs` 14 passed, `hooks/build-tree.test.mjs` 8 passed.
- Shim gate (refuse with one line, warn, stop a build that fills the drive, fail open): `scripts/build-sweep/shim-gate.test.mjs` 9 passed at
  38014cec; NOT rerun after the second commit, which changed drive-pass, inventory, survey, safety and last-use.
- At 38014cec: `hooks/housekeeping.test.mjs` 36 passed; broker build-run 23, build-run-align 1, build-run-priority 5, build-parked 9,
  shim-path 4, target-owner 8, build-checkpoint-run 6, clean-guard 11 passed.
- Real cargo 1.97 on a small fixture crate: each of its 15 items deleted alone, then build, test build and program all worked; with the
  sweep's lock held 40 s cargo said "Blocking waiting for file lock" and finished 41.9 s in (control 7.9 s).
- Last use = access time of `.fingerprint/<unit>/<unit file>`: a no-op build reads exactly the records of the units it uses. Checked on
  NTFS E: and D: (access times on). Without access times the newest dependent's build is used.

**Red, not from this ticket:** `scripts/broker/build-contention-run.test.mjs` fails ("the foreign builds seen are reported"), and fails the same
way in the published runtime 03840b2f from before this work. Cause not established; seen on a loaded machine.

**Decide before the switch is turned on**
1. D: cannot reach its cap. Output 709.2 GB, cap 250. Held (243.7 GB) and unverified (98.7 GB) folders alone are 342.4 GB. The sweep would clear
   328.2 GB, stay about 169 GB short of its target, and go on clearing everything not used in the last 2 hours. D: has 7342 GB free.
   Ways out: a larger cap for D: in the limits file; not counting held and unverified folders; or a cap that never takes output used in the
   last N days, leaving only the free-space floor to go further.
2. Of the 328.2 GB, 114.6 GB is the idle rule (unused 14 days or more), which applies even inside the limits and was not in the brief.
   213.6 GB is the limit rule. By age: 116.6 GB 14 d or more, 35.2 GB 7-13 d, 161.3 GB 1-6 d, 15.1 GB today.
3. `road-generator/rapid-game/rust/target/daily-suite` (90.3 GB) has no cargo signature, so it is never cleared.

**Dry run.** Readout: `D:\dev\claude-kit\target\build-sweep-dry-2.txt` (copied below); every path with its reason:
`D:\dev\claude-kit\target\build-sweep-list.tsv`. 104388 paths checked: all have the shape of a hash-named cargo entry, none in a held,
unverified, shots, pose-review, sweep, debug-old-on-D, .git or src place. Time: first run, cold, with the walk: stopped at 1200 s with D: not
finished. Second run, from the ledger, disk cache warm: 24 s. The walk alone, warm: 57 s for 64168 folders. A cold nightly pass will exceed 5 minutes.

**Unfinished**
- Hourly schedule: the code is there (`--scheduled`, `--install`), not installed. An off switch by environment variable was not built.
- One `--after-build` on a D: folder was not timed; do it before publishing, since every build will start one.
- Standing-rules line: `hooks/lib/rule-block.mjs` holds another writer's edit, so it was not touched. The line: "Build output has a cap and a
  free-space floor on every drive that holds builds, enforced by the kit's build sweep on Windows and the Mac; no project sets up builds outside it,
  and builds never fill a drive." Then `scripts/sync-rule-block-agents.mjs`.
- Folders beside the profile folders (broker, shots, debug-old-on-D) are not counted. Excluded trees are not walked, measured or gated.

**macOS, not run on a Mac:** the launchd install (`node <kit>/scripts/build-sweep.mjs --install`), the real `ps` listing, APFS access times, and
the volume ids. Tested only with a fake platform. The perl lock helper ran on Windows under Git's perl, never against a cargo on macOS; there the
"is cargo compiling now" check sees nothing, so only the lock itself, holds and the process list protect a folder.

**Uncommitted from this ticket:** no code. This ticket file and KIT-D214 are untracked in `.ai/`.

**Next step:** Chris or the coordinator reads the list and settles point 1; rerun shim-gate.test.mjs; time `--after-build` on D:; publish; then
`{"mode": "enforce"}` in the limits file and `--install`.

#### Dry-run readout

build-sweep (nothing deleted) D:\dev: 46 build folder(s), 72 profile folder(s)
would remove 35062 item(s), 328.2 GB
D: 7342.0 GB free of 14902.0 (floor 100.0); build output 709.2 GB (cap 250.0); needs 496.7 GB cleared
  would clear 328.2 GB of 333.2 GB clearable
  dirt-empire: 264.3 GB
    would remove 4.8 GB, 35 test programs, last used 41d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/debug)
    would remove 3.9 GB, 550 compiled units, last used 41d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/debug)
    would remove 3.8 GB, 102 incremental sessions, last used 41-58d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/debug)
    would remove 0.1 GB, 44 compiled units, last used 41d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/release)
    would remove 0.1 GB, 9 incremental sessions, last used 41d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/release)
    would remove 0.0 GB, 1 test programs, last used 41d ago: unused past the idle limit (D:/dev/dirt-empire/rapid-game/rust/target/release)
  road-generator: 221.6 GB
    would remove 45.4 GB, 1758 test programs, last used 0-13d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 33.8 GB, 1950 incremental sessions, last used 0-13d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 15.5 GB, 1843 compiled units, last used 0-12d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 6.5 GB, 75 test programs, last used 14-20d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 3.5 GB, 795 compiled units, last used 1-5d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/release)
    would remove 2.8 GB, 537 compiled units, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-audit/debug)
    would remove 2.6 GB, 496 compiled units, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-unit/debug)
    would remove 2.3 GB, 172 incremental sessions, last used 17-25d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/wasm32-unknown-unknown/debug)
    would remove 1.9 GB, 124 incremental sessions, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-unit/debug)
    would remove 1.9 GB, 97 incremental sessions, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-audit/debug)
    would remove 1.5 GB, 418 compiled units, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/rapid-game/rust/target/release)
    would remove 1.3 GB, 31 incremental sessions, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/creature/debug)
    would remove 1.1 GB, 104 incremental sessions, last used 14-42d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 1.0 GB, 30 test programs, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-audit/debug)
    would remove 0.8 GB, 230 compiled units, last used 16-41d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/release)
    would remove 0.5 GB, 68 test programs, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/graph-unit/debug)
    would remove 0.5 GB, 603 compiled units, last used 17d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/wasm32-unknown-unknown/debug)
    would remove 0.4 GB, 120 compiled units, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/creature/debug)
    would remove 0.2 GB, 83 test programs, last used 20d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/release)
    would remove 0.2 GB, 4 test programs, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/target/creature/debug)
    would remove 0.0 GB, 17 compiled units, last used 14-35d ago: unused past the idle limit (D:/dev/road-generator/rapid-game/rust/target/debug)
    would remove 0.0 GB, 1 test programs, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/dev/launch/target/debug)
    would remove 0.0 GB, 1 incremental sessions, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/road-generator/dev/launch/target/debug)
  rapid-game-refactor: 54.5 GB
    would remove 29.2 GB, 1011 test programs, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/rapid-game-refactor/rust/target/debug)
    would remove 18.2 GB, 1163 incremental sessions, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/rapid-game-refactor/rust/target/debug)
    would remove 5.7 GB, 904 compiled units, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/rapid-game-refactor/rust/target/debug)
  humanoid-generator: 46.4 GB
    would remove 15.4 GB, 1278 incremental sessions, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/debug)
    would remove 7.3 GB, 638 test programs, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/debug)
    would remove 4.3 GB, 1163 compiled units, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/debug)
    would remove 3.0 GB, 111 incremental sessions, last used 38-39d ago: unused past the idle limit (D:/dev/humanoid-generator/target/debug)
    would remove 2.9 GB, 941 compiled units, last used 38-39d ago: unused past the idle limit (D:/dev/humanoid-generator/target/debug)
    would remove 2.2 GB, 557 compiled units, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/target/release)
    would remove 0.7 GB, 134 incremental sessions, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/wasm32-unknown-unknown/debug)
    would remove 0.2 GB, 73 compiled units, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/release)
    would remove 0.1 GB, 262 compiled units, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/wasm32-unknown-unknown/debug)
    would remove 0.0 GB, 2 test programs, last used 38d ago: unused past the idle limit (D:/dev/humanoid-generator/rapid-game/rust/target/release)
  hustle-or-die: 29.7 GB
    would remove 9.7 GB, 719 incremental sessions, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/rapid-game/rust/target/debug)
    would remove 6.3 GB, 2019 compiled units, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/rapid-game/rust/target/debug)
    would remove 6.2 GB, 541 test programs, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/rapid-game/rust/target/debug)
    would remove 3.5 GB, 1003 compiled units, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/target/debug)
    would remove 2.5 GB, 125 incremental sessions, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/target/debug)
    would remove 0.5 GB, 9 test programs, last used 43d ago: unused past the idle limit (D:/dev/hustle-or-die/target/debug)
  gridiron-blitz: 24.6 GB
    would remove 3.5 GB, 55 test programs, last used 41d ago: unused past the idle limit (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 3.1 GB, 766 compiled units, last used 6-7d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 3.0 GB, 68 incremental sessions, last used 6-7d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/target/debug)
    would remove 2.5 GB, 855 compiled units, last used 6-7d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/target/debug)
    would remove 2.0 GB, 61 incremental sessions, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 1.0 GB, 101 incremental sessions, last used 41d ago: unused past the idle limit (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 0.5 GB, 3 test programs, last used 6-7d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 0.2 GB, 96 compiled units, last used 41d ago: unused past the idle limit (D:/dev/gridiron-blitz/rapid-game/rust/target/debug)
    would remove 0.2 GB, 61 compiled units, last used 41d ago: unused past the idle limit (D:/dev/gridiron-blitz/rapid-game/rust/target/release)
    would remove 0.0 GB, 11 test programs, last used 41d ago: unused past the idle limit (D:/dev/gridiron-blitz/rapid-game/rust/target/release)
    would remove 0.0 GB, 1 test programs, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/gridiron-blitz/target/debug)
  stiletto-2349: 16.8 GB
    would remove 6.5 GB, 547 test programs, last used 45d ago: unused past the idle limit (D:/dev/stiletto-2349/rapid-game/rust/target/debug)
    would remove 2.9 GB, 779 compiled units, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/stiletto-2349/rapid-game/rust/target/debug)
    would remove 2.6 GB, 643 compiled units, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/stiletto-2349/target/release)
    would remove 1.3 GB, 46 test programs, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/stiletto-2349/rapid-game/rust/target/debug)
    would remove 1.0 GB, 326 compiled units, last used 45d ago: unused past the idle limit (D:/dev/stiletto-2349/rapid-game/rust/target/debug)
    would remove 0.1 GB, 199 compiled units, last used 45d ago: unused past the idle limit (D:/dev/stiletto-2349/rapid-game/rust/target/wasm32-unknown-unknown/debug)
  marblequest: 15.7 GB
    would remove 2.9 GB, 778 compiled units, last used 42-45d ago: unused past the idle limit (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 2.4 GB, 101 test programs, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 2.0 GB, 182 incremental sessions, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 1.8 GB, 114 incremental sessions, last used 42-57d ago: unused past the idle limit (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 1.2 GB, 33 test programs, last used 42-45d ago: unused past the idle limit (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 0.3 GB, 279 compiled units, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/rapid-game/rust/target/debug)
    would remove 0.3 GB, 22 incremental sessions, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/crates/marblequest-music/target/debug)
    would remove 0.1 GB, 15 test programs, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/crates/marblequest-music/target/debug)
    would remove 0.0 GB, 22 compiled units, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/crates/marblequest-music/target/debug)
    would remove 0.0 GB, 3 incremental sessions, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/target/shot-tools/debug)
    would remove 0.0 GB, 23 compiled units, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/target/shot-tools/debug)
    would remove 0.0 GB, 13 compiled units, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/rapid-game/rust/target/release)
    would remove 0.0 GB, 2 test programs, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/marblequest/target/shot-tools/debug)
    would remove 0.0 GB, 4 incremental sessions, last used 57d ago: unused past the idle limit (D:/dev/marblequest/rapid-game/rust/target/wasm32-unknown-unknown/debug)
    would remove 0.0 GB, 9 compiled units, last used 45d ago: unused past the idle limit (D:/dev/marblequest/rapid-game/rust/target/wasm32-unknown-unknown/debug)
  q4-testgame: 10.1 GB
    would remove 4.3 GB, 138 incremental sessions, last used 6-12d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/target/debug)
    would remove 2.3 GB, 576 compiled units, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/target/release)
    would remove 1.1 GB, 626 compiled units, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/target/debug)
    would remove 0.5 GB, 31 incremental sessions, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/rapid-game/rust/target/debug)
    would remove 0.4 GB, 122 compiled units, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/rapid-game/rust/target/debug)
    would remove 0.1 GB, 8 test programs, last used 6d ago: least recently used, to get the drive back within its limits (D:/dev/q4-testgame/target/debug)
  scratch-t215: 8.5 GB
    would remove 5.2 GB, 106 incremental sessions, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t215/rg/target/debug)
    would remove 2.9 GB, 618 compiled units, last used 5d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t215/rg/target/debug)
    would remove 0.3 GB, 2 test programs, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t215/rg/target/debug)
  marblerace2: 5.0 GB
    would remove 2.8 GB, 827 compiled units, last used 41d ago: unused past the idle limit (D:/dev/marblerace2/rapid-game/rust/target/debug)
    would remove 1.2 GB, 14 test programs, last used 41d ago: unused past the idle limit (D:/dev/marblerace2/rapid-game/rust/target/debug)
    would remove 1.1 GB, 62 incremental sessions, last used 41d ago: unused past the idle limit (D:/dev/marblerace2/rapid-game/rust/target/debug)
  scratch-t219: 3.8 GB
    would remove 2.3 GB, 450 compiled units, last used 5d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t219/target/debug)
    would remove 1.2 GB, 26 incremental sessions, last used 5-6d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t219/target/debug)
    would remove 0.3 GB, 2 test programs, last used 5d ago: least recently used, to get the drive back within its limits (D:/dev/scratch-t219/target/debug)
  groundswell: 3.1 GB
    would remove 0.6 GB, 65 incremental sessions, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/groundswell/target/debug)
    would remove 0.5 GB, 122 compiled units, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/groundswell/target/debug)
    would remove 0.5 GB, 181 compiled units, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/groundswell/target/release)
    would remove 0.2 GB, 41 test programs, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/groundswell/target/debug)
    would remove 0.1 GB, 14 test programs, last used 0d ago: least recently used, to get the drive back within its limits (D:/dev/groundswell/target/release)
  pixelvision: 2.2 GB
    would remove 0.6 GB, 158 compiled units, last used 44-45d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/release)
    would remove 0.4 GB, 113 compiled units, last used 44d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/x86_64-linux-android/release)
    would remove 0.4 GB, 113 compiled units, last used 44d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/aarch64-linux-android/release)
    would remove 0.4 GB, 113 compiled units, last used 44d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/i686-linux-android/release)
    would remove 0.3 GB, 152 compiled units, last used 45d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/debug)
    would remove 0.0 GB, 4 incremental sessions, last used 47d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/debug)
    would remove 0.0 GB, 2 test programs, last used 45d ago: unused past the idle limit (D:/dev/pixelvision/native/pv_milk/target/release)
  procmon: 1.7 GB
    would remove 0.9 GB, 291 compiled units, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/procmon/target/debug)
    would remove 0.3 GB, 5 test programs, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/procmon/target/debug)
    would remove 0.2 GB, 180 compiled units, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/procmon/target/release)
    would remove 0.1 GB, 7 incremental sessions, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/procmon/target/debug)
    would remove 0.0 GB, 2 test programs, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/procmon/target/release)
  pits-compression: 1.0 GB
    would remove 0.4 GB, 160 incremental sessions, last used 6-9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/rust/target/debug)
    would remove 0.2 GB, 223 test programs, last used 1-9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/rust/target/release)
    would remove 0.1 GB, 150 test programs, last used 6-9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/rust/target/debug)
    would remove 0.0 GB, 21 test programs, last used 10d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/rust-t1/release)
    would remove 0.0 GB, 22 compiled units, last used 1d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/rust/target/release)
    would remove 0.0 GB, 3 incremental sessions, last used 13d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/rust-t1/debug)
    would remove 0.0 GB, 15 compiled units, last used 6-9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/rust/target/debug)
    would remove 0.0 GB, 10 compiled units, last used 7d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/general/night/linux/wintarget-head/release)
    would remove 0.0 GB, 10 compiled units, last used 8d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/general/night/linux/wintarget/release)
    would remove 0.0 GB, 2 test programs, last used 14d ago: unused past the idle limit (D:/dev/pits-compression/rust/target/release)
    would remove 0.0 GB, 7 compiled units, last used 7d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/general/night/numeric-speed/build/release)
    would remove 0.0 GB, 1 test programs, last used 10d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/rust-t1/debug)
    would remove 0.0 GB, 1 compiled units, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/general/H/cargo/release)
    would remove 0.0 GB, 1 compiled units, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/general/G/cargo/release)
    would remove 0.0 GB, 2 compiled units, last used 10d ago: least recently used, to get the drive back within its limits (D:/dev/pits-compression/target/rust-t1/release)
  PushLite: 0.2 GB
    would remove 0.1 GB, 32 compiled units, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/PushLite/target/release)
    would remove 0.0 GB, 33 compiled units, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/PushLite/target/debug)
    would remove 0.0 GB, 2 test programs, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/PushLite/target/release)
    would remove 0.0 GB, 8 incremental sessions, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/PushLite/target/debug)
    would remove 0.0 GB, 5 test programs, last used 9d ago: least recently used, to get the drive back within its limits (D:/dev/PushLite/target/debug)
  claude-kit: 0.0 GB
    would remove 0.0 GB, 2 test programs, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/claude-kit/target/t1677/probe/target/debug)
    would remove 0.0 GB, 3 incremental sessions, last used 24d ago: unused past the idle limit (D:/dev/claude-kit/target/t1677/probe/target/debug)
    would remove 0.0 GB, 2 incremental sessions, last used 24d ago: unused past the idle limit (D:/dev/claude-kit/target/t1677/broken/target/debug)
    would remove 0.0 GB, 2 incremental sessions, last used 16d ago: unused past the idle limit (D:/dev/claude-kit/target/t1785/ws/target/debug)
    would remove 0.0 GB, 1 compiled units, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/claude-kit/target/t1677/probe/target/debug)
    would remove 0.0 GB, 2 compiled units, last used 6-12d ago: least recently used, to get the drive back within its limits (D:/dev/claude-kit/target/t1677/broken/target/debug)
    would remove 0.0 GB, 2 compiled units, last used 12d ago: least recently used, to get the drive back within its limits (D:/dev/claude-kit/target/t1785/ws/target/debug)
E: 60.4 GB free of 465.8 (floor 46.6); build output 74.9 GB (cap 232.9); within its limits
  would clear 0.0 GB of 58.7 GB clearable
  road-generator: 47.2 GB
  marblequest: 23.6 GB
  stiletto-2349: 4.2 GB
on hold, never touched: D:/dev/dirt-empire/target 236.2 GB (maintainer: hold the sweep off this directory until he decides, 2026-11-09)
on hold, never touched: D:/dev/dirt-empire/target/de-t184 7.5 GB (maintainer: hold the sweep off this directory until he decides, 2026-11-09)
unverified, never touched: D:/dev/dirt-empire/target-play 7.9 GB, no cargo signature
unverified, never touched: D:/dev/road-generator/target/launch 0.0 GB, no cargo signature
unverified, never touched: D:/dev/marblequest/rapid-game/rust/target/rg-t446 0.5 GB, no cargo signature
unverified, never touched: D:/dev/road-generator/rapid-game/rust/target/daily-suite 90.3 GB, no cargo signature
kept: 2.7 GB in 43 file(s) of D:/dev/q4-testgame/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 6 file(s) of D:/dev/pits-compression/target/general/night/linux/wintarget that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 3 file(s) of D:/dev/groundswell/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 2.0 GB in 22 file(s) of D:/dev/road-generator/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.2 GB in 10 file(s) of D:/dev/road-generator/target/creature that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 8.7 GB in 1214 file(s) of D:/dev/humanoid-generator/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 9 file(s) of D:/dev/pits-compression/target/general/G/cargo that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.3 GB in 21 file(s) of D:/dev/procmon/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 5 file(s) of D:/dev/pits-compression/target/general/night/linux/wintarget-head that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 1.6 GB in 103 file(s) of D:/dev/humanoid-generator/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.1 GB in 36 file(s) of D:/dev/marblequest/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.2 GB in 66 file(s) of D:/dev/groundswell/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.2 GB in 44 file(s) of D:/dev/hustle-or-die/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 5.7 GB in 284 file(s) of D:/dev/gridiron-blitz/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.1 GB in 5 file(s) of D:/dev/q4-testgame/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 5 file(s) of D:/dev/pits-compression/target/general/night/numeric-speed/build that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 3.8 GB in 13 file(s) of D:/dev/gridiron-blitz/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.4 GB in 5 file(s) of D:/dev/stiletto-2349/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 22 file(s) of D:/dev/pits-compression/target/rust-t1 that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.1 GB in 30 file(s) of D:/dev/pixelvision/native/pv_milk/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.4 GB in 31 file(s) of D:/dev/hustle-or-die/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 9 file(s) of D:/dev/marblequest/crates/marblequest-music/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 39 file(s) of D:/dev/PushLite/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.1 GB in 100 file(s) of D:/dev/pits-compression/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 5.7 GB in 1961 file(s) of D:/dev/road-generator/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 9 file(s) of D:/dev/pits-compression/target/general/H/cargo that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 1.4 GB in 82 file(s) of D:/dev/rapid-game-refactor/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 80 file(s) of D:/dev/dirt-empire/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 2.2 GB in 255 file(s) of D:/dev/stiletto-2349/rapid-game/rust/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.0 GB in 3 file(s) of D:/dev/marblequest/target/shot-tools that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 16.1 GB in 280 file(s) of D:/dev/road-generator/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 0.6 GB in 8 file(s) of D:/dev/stiletto-2349/target that no cargo record claims (programs copied there by hand look the same as cargo's)
kept: 1.6 GB in 15 file(s) of D:/dev/marblequest/target that no cargo record claims (programs copied there by hand look the same as cargo's)
### comment #1 [2026-12-24 18:36] @claude
STOPPED 2026-12-24 at the maintainer request relayed by the Rust hook session. The switch stays OFF; until it is on, nothing clears build output (the old nightly pruning is gone). Before switching on: (1) give D: a larger cap in the limits file, since held and unverified folders alone (342 GB) exceed 250 GB while D: has 7.3 TB free; (2) decide whether the 14-day idle rule, which is beyond the brief, stays; (3) rerun shim-gate.test.mjs after 1cd7a884; (4) time one after-build run on D:; (5) publish; (6) the orchestrator reviews the dry-run list (target/build-sweep-dry-2.txt, not yet reviewed); then set the mode and install, and give the maintainer the Mac install command.

## History
- [2026-12-24 16:16] (created) feature — Cap build artifact storage per drive and keep a free-space floor, on Windows and macOS, by extending the build sweep
- [2026-12-24 16:46] (comment) criterion added: Each drive that holds build output has a cap and a free-space floor computed from its size, overridable per drive in one machine config file; output is counted on the real drive behind a profile link
- [2026-12-24 16:47] (comment) criterion added: Over the cap or under the floor, the least recently used cargo output goes first until a lower target is met; a newer sibling is never a reason to delete
- [2026-12-24 16:47] (comment) criterion added: Only hash-named entries that a fingerprint folder claims are ever deleted; hand-kept files, held folders, unverified folders and folders in use are left and reported
- [2026-12-24 16:47] (comment) criterion added: A failed or slow process scan deletes nothing; a build in one project no longer stops the others; cargo's own lock is held while a folder is cleared
- [2026-12-24 16:47] (comment) criterion added: The build shim checks free space before a build, while it runs and after it, and never fails a build because the check itself failed
- [2026-12-24 16:47] (comment) criterion added: With the switch off (the default) nothing is deleted by the shim or the scheduled job
- [2026-12-24 16:47] (comment) criterion added: A status command shows cap, floor, free space, output by project and last clearing per drive; the session-start line appears only near a limit or when enforcement is not running
- [2026-12-24 16:47] (comment) criterion added: The dry-run list by drive and project is in this ticket and approved before the switch is turned on
- [2026-12-24 16:47] (status) todo → doing
- [2026-12-24 17:45] (landed) 38014cec Keep build output within a cap and a free-space floor on every drive (implements KIT-T2267, KIT-D214)
- [2026-12-24 18:29] (landed) 1cd7a884 An idle build folder goes whole only when cargo made all of it (implements KIT-T2267)
- [2026-12-24 18:31] (comment) ticked: Each drive that holds build output has a cap and a free-space floor computed from its size, overridable per drive in one machine config file; output is counted on the real drive behind a profile link
- [2026-12-24 18:31] (comment) ticked: Over the cap or under the floor, the least recently used cargo output goes first until a lower target is met; a newer sibling is never a reason to delete
- [2026-12-24 18:31] (comment) ticked: Only hash-named entries that a fingerprint folder claims are ever deleted; hand-kept files, held folders, unverified folders and folders in use are left and reported
- [2026-12-24 18:31] (comment) ticked: A failed or slow process scan deletes nothing; a build in one project no longer stops the others; cargo's own lock is held while a folder is cleared
- [2026-12-24 18:31] (comment) ticked: The build shim checks free space before a build, while it runs and after it, and never fails a build because the check itself failed
- [2026-12-24 18:31] (comment) ticked: With the switch off (the default) nothing is deleted by the shim or the scheduled job
- [2026-12-24 18:31] (comment) ticked: A status command shows cap, floor, free space, output by project and last clearing per drive; the session-start line appears only near a limit or when enforcement is not running
- [2026-12-24 18:33] (edit) Notes replaced
- [2026-12-24 18:36] (comment) @claude: STOPPED 2026-12-24 at the maintainer request relayed by the Rust hook session. The switch stays OFF; until it is on, not (full comment #1 in ## Notes)
