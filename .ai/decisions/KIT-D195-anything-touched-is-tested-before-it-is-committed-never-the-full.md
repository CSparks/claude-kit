---
id: KIT-D195
title: Anything touched is tested before it is committed; never the full suite; kit-wide
summary: Chris 2026-12-15. In every project the kit governs, the tests covering what a change touched run before that change is committed. The full suite is not part of committing or pushing; it runs intermittently, ideally once a day on a quiet machine.
date: 2026-12-15
supersedes: KIT-D163 KIT-D162 KIT-D161
source: 
implemented_by: KIT-T1963
no_work: 
revised: 2026-12-15
---


**Maintainer:** "The policy should be anything that was touched gets tested before commits. NOt full suite. That should be Claude Kit truth all over." Same session, earlier: "We need to be compartmentalizing. There should be no full test before pre-push. There should just be test coverage for the changes that can run independently." and "Full suite tests should be intermittently. Ideally once per day on a quiet machine."

**Decision:**
1. Before a commit, the tests covering what the change touched are run.
2. A commit never runs or waits on the full suite, and neither does a push.
3. The full suite runs intermittently, ideally once per day, on a quiet machine.
4. This holds in every project: standing-rules block, global contract, agent definitions, gates.

**Why:** touched code is verified where it is cheap; unrelated tests do not block work or load the machine.
