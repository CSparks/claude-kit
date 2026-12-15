---
id: KIT-D162
title: No test gate on commit: a commit or landing never waits on a test run, because projects share one machine
summary: Chris 2026-11-11 - committing must not be gated on running tests; several projects share this machine and the runs are too taxing (superseded by KIT-D195)
date: 2026-11-11
supersedes: 
source: Chris 2026-11-11, road-generator session (d7f52e60)
status: superseded
revised: 2026-12-15
---


**Decision:** A commit is not gated on a test run. No hook, broker step or landing flow runs tests as a condition of committing.

**Maintainer:** "There should not be a test gate for commit since multiple projects share this machine and it's very taxing."

**Why:** every project's builds draw on one machine-wide pool of build cores; a test run forced at each commit or landing blocks work in the other checkouts (KIT-T1056, KIT-D160, KIT-D161).

**Assistant-added:** (unconfirmed) reading of scope: this covers the broker's land gate that builds and runs tests before a landing commits, and any pre-commit hook that runs a suite. Agents still run the targeted tests for what they changed as part of the work (KIT-D161), by their own choice of scope, and report the counts; the commit just does not wait on a gate-run suite. Not ruled, and to be confirmed with him before any change: (a) whether the commit gate's evidence floor (KIT-T061: a closing ticket must cite a test artifact or `[no-test: reason]`), which reads text and runs nothing, stays; (b) whether the kit's own `publish:runtime`, which runs the kit suite before moving the runtime, counts as a commit gate; (c) whether cheap non-test checks at landing (compile check, lints, the framework conformance test) stay.

**Relates:** KIT-D160, KIT-D161, KIT-T1057, KIT-T061.
