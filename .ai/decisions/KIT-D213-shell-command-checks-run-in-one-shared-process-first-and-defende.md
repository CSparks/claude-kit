---
id: KIT-D213
title: Shell command checks run in one shared process first, and Defender is recorded before any exclusion
summary: Chris 2026-12-24, by questionnaire. The kit's shell-command checks move into one shared process, with one full kit test suite run and a CPU figure before and after; file-edit checks follow only if the saving is real. Windows Defender is recorded first; no exclusion is added yet.
date: 2026-12-24
supersedes: 
source: 
implemented_by: KIT-T2257
no_work: 
---


**Maintainer:** chose "(Recommended) Shell commands first" for how to rework the kit's checks, and "(Recommended) Record it first" for Windows Defender (questionnaire, 2026-12-24).

**Decision:**
1. The checks for shell commands move into one shared process. The kit's full test suite is run once for this change; that run is approved. The CPU per command is reported before and after.
2. The checks for file edits follow only if the measured saving is real. Converting every check at once was offered and not chosen.
3. Windows Defender keeps its settings. Chris runs a two-minute recording in an administrator window; an exclusion is decided after the report.

**Why:** a shell command cost about 70 processes and about 10 s of CPU in a probe on a busy machine. Defender used 3.5 to 5 cores during builds, but what it scans is not known.

**Rejected:** every check at once; leaving the checks alone; skipping the build folders before a recording; leaving Defender alone.

**Relates:** KIT-T2257, KIT-T2249, KIT-T2254.
