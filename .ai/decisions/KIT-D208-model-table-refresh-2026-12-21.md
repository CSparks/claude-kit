---
id: KIT-D208
title: Model table refresh 2026-12-21: newer models than the dispatch aliases
status: accepted
date: 2026-12-21
supersedes: KIT-D080
source: research/models-2026-12-21.md
summary: Aliases move to claude-opus-5-6 and claude-sonnet-5-6 on the signed refresh of 2026-12-21; no row family changes
no_work: alias move in .ai/config.yml is the whole action
revised: 2026-12-22
---

**Decision:** (proposed) Move these aliases in .ai/config.yml dispatch.aliases and re-evaluate the job rows against the new cost and capability:

- opus: alias claude-opus-5-5 -> claude-opus-5-6
- sonnet: alias claude-sonnet-5-5 -> claude-sonnet-5-6

**Why:** scripts/model-refresh.mjs found a model newer than the alias for its family. The dispatch gate blocks until the aliases move. See research/models-2026-12-21.md. Accepting this sets status to accepted and updates the aliases and row evidence dates.
