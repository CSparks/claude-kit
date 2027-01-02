---
id: KIT-T2740
title: A clean session starts at 78k tokens while the startup budget line reports 19,347 of 25,000.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T05:48:07Z
updated: 2027-01-02T05:48:07Z
---

## Description
A clean session starts at 78k tokens while the startup budget line reports 19,347 of 25,000. Measured in GrooveGrid 2027-01-01, session 337435fc: global CLAUDE.md 33k chars, project CLAUDE.md 16k, memory index 5k, session-start hooks 22k, skill list 36k, agent list 20k (plugins included), the rest harness prompt and tools. Root cause: context-budget counts files and orientation only, so skill and agent lists from every plugin and the harness share go unseen, and nothing warns at the real total. Also: one refusal prints 2 to 5k chars of exclusion help and triage text every time; about six came to some 20k chars. Chris: 'This has to be a Kit bug'. Fix: count the real first-request size from the transcript usage, warn on it, cut the kit's own share (contract, lists, orientation), and print refusal boilerplate once per session.

kit-bug-shape: cap:bug:a-clean-session-starts-at-78k-tokens-while-the-s:0806edf3
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
HANDOFF. Done (commit 019bb12c, published): every kit skill and agent description shortened, old text kept in the same file under full_description; listing chars kit agents 9938 to 2596, kit skills 4529 to 2040. Measured: interactive session 337435fc first request 77886 tokens; headless claude -p session 6aeb7db6 after: 69071 (not like for like: its lists differ and it had 1320 chars of prompt-hook text against 9130). NOT DONE, in order: (1) contract cut: user-config/CLAUDE.global.md had another writer uncommitted edit; move text to docs/ with a pointer, list every moved line, then node bootstrap.mjs (a publish does not recompose the home CLAUDE.md). (2) hook cut: SessionStart 22k chars (standing rules 6.4k, orientation about 9k under ORIENT_BUDGET_BYTES), UserPromptSubmit 9k (closing-reply shape is closing_reply::shape_hint, pinned to its JavaScript by hook-reply-rules tests/files.rs). (3) budget line from the real first request: hook-orient/src/cost.rs counts files and orientation only; use input + cache read + cache creation of the first assistant entry of the newest transcript (none exists at a session own start), warn past 25k, show the split. (4) refusal boilerplate once per session. Transcript attachment types that carry the sizes: instructions, skill_listing, agent_listing_delta, hook_additional_context, deferred_tools_delta, mcp_instructions_delta, prompt_snapshot.

## History
- [2027-01-02 05:48] (created) bug — A clean session starts at 78k tokens while the startup budget line reports 19,347 of 25,000.
