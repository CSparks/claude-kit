---
id: KIT-T2748
title: builds --cancel says a run is cancelled but leaves its kit-build/cargo child alive (run-20270102060310-3s8e, child pid 67436 still…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:25:27Z
updated: 2027-01-02T07:26:28Z
---

## Description
builds --cancel says a run is cancelled but leaves its kit-build/cargo child alive (run-20270102060310-3s8e, child pid 67436 still compiling over 4 min later, holding the folder lock and refusing the edit that fixes the crate). Root cause to check: cancel ends the sh runner, not its process tree, when the command is a script.

kit-bug-shape: cap:bug:builds-cancel-says-a-run-is-cancelled-but-leaves:3575759b
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Handoff. Jobs: KIT-T2748 only. State: cause found: the cancelled run was 'sh target/sb3/fan-gum3.sh' (script, cargo shim, kit-build, cargo); kit-builds/src/worker.rs stop_command ends it with taskkill /T alone (kit-base/src/tree_stop.rs), which follows parent ids and misses a grandchild whose middle shell has ended. A failing test is written, uncommitted: kit-api/tests/runs.rs a_cancel_ends_what_the_script_started_however_deep_and_names_it (fails today at the 'stopped:' assert). Next: hold the run in a Windows job object taken at spawn (kit-base/src/runner.rs StartedTree, runner/job.rs) WITHOUT JOB_OBJECT_LIMIT_BREAKAWAY_OK, since MSYS leaves a job that allows breakaway (not checked here) and no kit Rust asks to break away; list its process ids before the kill, add them to StoppedTree's members so the folder stays taken until all are gone, write them to the record field 'stopped' and print 'stopped: <name pid>, ...' from kit-builds/src/cancel.rs and the run output. Files: the four named and the test.

Fixed. A run is now held at spawn in a Windows job that no process leaves (kit-base runner::StartedTree::closed, runner/job.rs); a cancel or limit lists the job's processes, ends them (sparing mspdbsrv.exe and sccache.exe), keeps the build folder until they are gone and prints 'stopped: name pid, ...' in the cancel answer and the run's result. Test evidence: kit-base --lib job:: tree_stop:: 3 passed (includes a job nested inside the run's and a spared server); kit-api --test runs a_cancel_ends_what_the_script_started..., a_run_outlives..., a_run_past_its_limit..., what_a_stopped_run... 4 passed; with the old breakaway job swapped in, the cancel test fails ('it still runs: 22 then 26'), so MSYS leaving a job that allows breakaway is confirmed. The earlier test had a quoting fault (the loop never ran) and is corrected. Known limits: a kit background program (hook service, storage sweep, a nested run's worker) first started from inside a run sits in its job and ends with a cancel of that run; only the two compiler servers are spared. Unix branches not compiled here. The exact chain script, cargo shim, kit-build, cargo under a cancel was not run as such; the nested job is covered by the unit test.

Real chain run on the live runtime 378a34f5: builds --run of a cargo test, then --cancel, printed 'stopped:' naming bash, conhost, sh, kit-build, two cargo and nine rustc processes; the kit-build pid was gone afterwards. This supersedes the 'not run as such' line above.

## History
- [2027-01-02 06:25] (created) bug — builds --cancel says a run is cancelled but leaves its kit-build/cargo child alive (run-20270102060310-3s8e, child pid 67436 still…
- [2027-01-02 07:26] (status) todo → review
