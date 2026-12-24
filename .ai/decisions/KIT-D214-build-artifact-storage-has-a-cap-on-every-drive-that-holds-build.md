---
id: KIT-D214
title: Build artifact storage has a cap on every drive that holds builds, enforced by one claude-kit tool on Windows and the Mac
summary: Chris 2026-12-24. Every place that builds has a cap on build artifact storage, enforced automatically by one tool in claude-kit on Windows and the Mac, and builds never fill a drive. Extends the nightly sweep of KIT-D106, whose keep-the-newest-generation rule no longer overrides the cap.
date: 2026-12-24
supersedes: KIT-D106
source: 
implemented_by: KIT-T2267
no_work: 
---


**Maintainer:** "WE need automation somewhere for that. This is a good exercise in that. There's no reason a 500GB SSD shouldn't be enough. Centralize that tool in claude-kit since it also runs on the mac as well and make sure it doesn't fill the drive completely. I will also clear up some space by getting rid of the STeam library on there, but there needs to be a cap on build artifact storage anywhere that we set up builds. This is getting out of hand."

**Decision:**
1. Every drive that holds build output has a cap on the total size of that output, in every project, submodule and linked build folder.
2. A drive also has a free-space floor. Builds never fill it.
3. One tool in claude-kit enforces both, automatically, on Windows and macOS. It extends the build sweep; there is no second tool.
4. The automatic nightly sweep of KIT-D106 stays. Its rule that the newest generation of every crate always survives gives way to the cap and the floor, and "older than a newer sibling" stops being a reason to delete.
5. The hold list, the cargo-signature checks and the live-build guard stay.

**Set by Claude, not his words; one config value each, changeable:** a cap of 250 GB per drive, or half the drive when that is smaller; a floor of 40 GB, or 10 percent of the drive when that is larger, never more than 100 GB; the least recently used output goes first.

**Why:** the sweep has no size limit. It skipped every project on 11 of 24 nights because one build ran somewhere, 2026-12-24 among them, and then removed 316 and 414 GB in single nights. road-generator grew from 29 to 48 GB on E: in eight hours.

**Rejected:** a separate cleanup script per project or per machine; leaving the size to the nightly run alone.

**His own step:** he removes the Steam library from E:. No tool touches it.

**Relates:** KIT-T636, KIT-T911, KIT-T1470, KIT-T1689, KIT-T2223, KIT-N015 (findings 3 to 6).
