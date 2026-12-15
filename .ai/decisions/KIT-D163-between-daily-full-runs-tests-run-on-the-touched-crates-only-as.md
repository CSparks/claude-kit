---
id: KIT-D163
title: Between daily full runs, tests run on the touched crates only, as needed and never implicitly; the kit publish is covered by the no-test-gate rule (extends KIT-D162)
summary: Chris 2026-11-11 - confirms the kit publish counts as a commit gate; between daily full runs tests run on the touched crates, when needed, started deliberately and never as an implicit step (superseded by KIT-D195)
date: 2026-11-11
supersedes: 
source: Chris 2026-11-11, road-generator session (d7f52e60)
status: superseded
revised: 2026-12-15
---


**Decision:** (1) The kit's runtime publish is covered by KIT-D162: it does not gate on a full test run. (2) Between the daily full runs, tests run on the touched crates only. (3) They run as needed, started deliberately by whoever is doing the work; nothing runs them implicitly.

**Maintainer:** Asked whether the kit publish, which runs the kit's own tests before moving the runtime, counts as a commit gate under KIT-D162, he said: "Yes, exactly. Tests between daily test suites run on the touched crates." then "As needed." and "Not implicitly."

**Why:** the same as KIT-D160 to KIT-D162: test runs on a shared machine block every project, so they happen on purpose, at the smallest scope, with the full run once a day on his say.

**Assistant-added:** (unconfirmed) consequences drawn: no hook, broker step, publish step or land flow starts a test run on its own; an agent chooses to run the tests of the crates (or kit modules) it touched and reports the counts; `publish:runtime` moves the runtime without running the kit suite, or at most the tests of the files the publish range touched when the publisher asks for them. Not ruled: whether a publish keeps any cheap non-test check (syntax load, lint).

**Relates:** KIT-D160, KIT-D161, KIT-D162, KIT-T1057, KIT-T1036.
