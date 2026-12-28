---
id: KIT-D240
title: No file writes while there is a build running
summary: Chris withdrew his answer of minutes before to take the build lock off edits; the lock stays, and agents on one project are to coordinate their builds
date: 2026-12-27
supersedes: 
source: conversation 2026-12-27 (Chris)
implemented_by: 
no_work: 
---


**Decision:** No file writes while there is a build running. Item 4 of KIT-D167 stands.

**Maintainer:** "I do not want file writes while there is a build running." "To be clear." Then: "I think one thing we need to do is create a system that allows agents working on the same project to coordinate builds." Earlier the same evening: "DIDN'T WE HAVE A FUCKING SYSTEM THAT QUEUED UP WRITES BEHIND A BUILD SO THAT THE WRITES DIDN'T GET IN THE WAY AND BUILDS WAITED ON OTHER BUILDS TO FINSIH WITH A FUCKIGN DEBOUNCE IF THERE WRE SOME LAST FUCKIGN MINUTE CHANGES?1"

**Why:** Taking the lock off would have let writes land in a running build, which he does not want.

**Rejected:** taking the build lock off file edits. He had answered "(Recommended) Do both, lock first" to that questionnaire a few minutes before; this ruling replaces the lock part of the answer. No code was changed for it. The other part, moving the build runner from Node to Rust, stands.

**Assistant-added:** The proposed shape of the coordination is in the ticket that cites this decision. It is a proposal, not his ruling.

**Relates:** KIT-D167, KIT-D139, KIT-D236, KIT-D238, KIT-D115.
