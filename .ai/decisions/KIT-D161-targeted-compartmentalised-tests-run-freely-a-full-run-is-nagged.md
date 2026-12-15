---
id: KIT-D161
title: Targeted, compartmentalised tests run freely; a full run is nagged daily and started only by the maintainer, never automatically (amends KIT-D160)
summary: Chris 2026-11-11 - targeted suites for the code being worked on are fine and must be compartmentalised to keep builds short; a daily nag asks for at least one full run; the full run is never automatic (superseded by KIT-D195)
date: 2026-11-11
supersedes: 
source: Chris 2026-11-11, road-generator session (d7f52e60)
status: superseded
revised: 2026-12-15
---


**Decision:** (1) Targeted test suites for the code being worked on run without approval. (2) Tests are compartmentalised so a targeted run builds as little as possible. (3) A daily nag reminds the maintainer to run at least one full test run. (4) The full run is never started automatically; he starts it.

**Maintainer:** "Targeted test suites for the code being worked on are OK, but they should be compoartmentalized to minimize build time and there SHOULD be a daily nag about at least runing one full test run, but it should NOT be automatic, because it's blocking work from getting done."

**Why:** automatic full suites hold the machine's build cores and block work in every checkout (KIT-T1056); with no full run at all, regressions outside the targeted set go unseen, so a daily reminder keeps one happening on his schedule.

**Assistant-added:** (unconfirmed) consequences drawn: the broker's post-land `suite-<sha>` job is removed as an automatic step and replaced by the deferred record plus the nag; the nag is one line at session start per project (and in the cross-project briefing) naming the days since the last full run and the one command or approval that starts it; "compartmentalised" is read as test targets split by crate and concern so `cargo test -p <crate> --test <name>` compiles only that target, with a kit check that flags a test binary whose build pulls the whole game. Not ruled: the nag's exact place and wording, and whether one full run per project or per machine satisfies the day.

**Relates:** KIT-D160, KIT-T1057, KIT-T1056, KIT-D104.
