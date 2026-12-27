---
id: KIT-T2465
title: builds --wait answers free while another writer's cargo test that is already running is only between two compile targets; the next edit is…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T21:11:48Z
updated: 2026-12-27T21:39:14Z
---

## Description
builds --wait answers free while another writer's cargo test that is already running is only between two compile targets; the next edit is then refused by checkout-holder with 'this build was already running when builds --wait returned free; it began compiling again (the next target) since'. Seen twice on 2026-12-27 in marblequest: free at 21:05:06Z then refused by pid 50208, free at 21:06:06Z then refused by pid 45936. Cost: a one-line fix to a broken crate missed two gaps. Root cause to check: the wait reads the compile phase of a run, not whether the run has targets left to compile. Related: KIT-T2443 (in review).

kit-bug-shape: cap:bug:builds-wait-answers-free-while-another-writer-s-:4e279fd3
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same cause as KIT-T2466 cause 2, fixed in cc05fb70. The builds were not between targets, they had just started: pid 50208 was 11 s old when it refused at 21:05:15Z (started 21:05:04, free said 21:05:06); pid 45936 was 4 s old at 21:06:09Z (started 21:06:05, free said 21:06:06). The wait read the running builds, then the queue and the free memory (1.2 s and more), and answered from the first list. It now reads the running builds once more, last. Test: build-wait.test.mjs, case KIT-T2466. Not live until the next publish.

## History
- [2026-12-27 21:11] (created) bug — builds --wait answers free while another writer's cargo test that is already running is only between two compile targets; the next edit is…
- [2026-12-27 21:39] (status) todo → review
