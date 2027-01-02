---
id: KIT-T2749
title: file_calls test of kit-base is red on main (2027-01-02): unlisted hook-holder-beat/src/crate_paths.rs and…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:46:25Z
updated: 2027-01-02T07:27:21Z
---

## Description
file_calls test of kit-base is red on main (2027-01-02): unlisted hook-holder-beat/src/crate_paths.rs and kit-broker/src/slots/landed_edits.rs; over their listed count hook-orient/src/cost.rs (6 of 3), hook-file-rules/src/crate_checks/records.rs (3 of 2, the read of commit 30491456d) and kit-build (62 of 54)

kit-bug-shape: cap:bug:file-calls-test-of-kit-base-is-red-on-main-2027-:2ff8855d
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed on committed code; the same fault was filed twice (also KIT-T2751, whose writer worked beside this one). The records.rs and landed_edits.rs reads and the four build-runner modules and hook-orient size line went through kit_base::local_files in 76329759 and ecf00d72 (KIT-T2751), which took the needless reads out. Left over from 80d02812 (KIT-T2750): kit-broker/src/slots/edit_place.rs, 2 calls, both needed: fs::write and fs::remove_file of the kit's own refused-edit record, which the shared reader does not do; listed as 2 under the kit's own records. Evidence: cargo test -p kit-base --test file_calls: on the working tree only three untracked files of other writers remain unlisted (hook-holder-beat/src/crate_paths.rs, kit-store/src/rules/add.rs, render.rs), none on main.

Not checked on a clean tree: the test was only run on the shared checkout, where it stays red for three untracked files of other writers, so 'none on main' above is inferred.

## History
- [2027-01-02 06:46] (created) bug — file_calls test of kit-base is red on main (2027-01-02): unlisted hook-holder-beat/src/crate_paths.rs and…
- [2027-01-02 07:27] (status) todo → review
