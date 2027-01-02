---
id: KIT-D254
title: A large agent hands its work to a fresh one, and agents' saved context is kept for an hour
summary: 
date: 2027-01-02
supersedes: KIT-D149
source: 
implemented_by: KIT-T2741
no_work: 
amends: KIT-D158#1 KIT-D158#4
revised: 2027-01-02
---


**Maintainer:** "Another agent burned MILLLIONS of tokens yesterday by constantly re-reading it's context. SOmething is fucked." Then, told of two changes (keep agents' saved context for an hour; hand work to a fresh agent once one gets large, which changes the rule that agents have no size limit): "Those all need to be addressed right now." Later, of the size limit: "I would raise that limit."

**Decision:** (1) Agents' saved context is kept for an hour (`subagentPromptCacheTtl` = `1h` in the user settings). (2) An agent that has grown large hands its work to a fresh agent. This ends the part of KIT-D149 that set no size limit; [not his words] its waste detector stays. [not his words]

**Assistant-added:** The sizes are Claude's choice and can be tuned; they stand in `dispatch.agent_size` of the kit's `.ai/config.yml`, raised to 400k (no new job) and 500k (finish the step, write the Handoff, end) on his word to raise the limit. A finished run is reported as wasteful for three or more full rebuilds of its context, not for its size. No work is cut off or discarded.

**Why:** In 48 hours agents re-read 1.9 billion tokens at 231k a step on average, with 504 full rebuilds of their context (KIT-T2741).
