---
id: KIT-T2414
title: process failure 2026-12-26: Chris's ruling given to Codex (strum, legato and bend into Groundswell, used in generation, 12:16 CST) was not…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T19:52:31Z
updated: 2026-12-26T19:52:31Z
---

## Description
process failure 2026-12-26: Chris's ruling given to Codex (strum, legato and bend into Groundswell, used in generation, 12:16 CST) was not recorded as a decision in any store; a Claude review 90 minutes later judged the work as against the earlier ruling GG-D162. Root cause: nothing in a Codex session captures a maintainer directive the turn it is said

kit-bug-shape: cap:bug:process-failure-2026-12-26-chris-s-ruling-given-:f52f0f7b
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
### Findings (2026-12-26): three of the kit's Codex hooks are switched off
- ~/.codex/config.toml `[hooks.state]` has `enabled = false` on the kit's `session_start`, `pre_tool_use` and `user_prompt_submit` hooks. times.jsonl holds no SessionStart, PreToolUse or UserPromptSubmit row of any Codex session (01a2...), only PostToolUse, Stop, PreCompact, SubagentStart, SubagentStop.
- So a Codex main thread gets no standing rules (which carry "Record a rule or decision he states that turn"), no prompt capture and no gate before a tool call. Who switched them off, and whether on purpose: not checked.
- Cure (maintainer's action): enable the three hooks in Codex (`/hooks`). No kit code changed.
- Prevention: rust/crates/hook-riders/src/gates_off_notice.rs, on PostToolUse among others, names the kit hooks config.toml holds switched off; test in rust/crates/hook-riders/tests/gates_off.rs.
- Open: with the hooks on, whether the record-a-ruling rule reaches Codex and survives a compaction is not checked.

## History
- [2026-12-26 19:52] (created) bug — process failure 2026-12-26: Chris's ruling given to Codex (strum, legato and bend into Groundswell, used in generation, 12:16 CST) was not…
