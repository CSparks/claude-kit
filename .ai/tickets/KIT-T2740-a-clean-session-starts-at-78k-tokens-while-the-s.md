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

Maintainer, 2027-01-02, adding to KIT-D255: "Tiered and contextualized." So each rule also states its context: project kind, the act in hand (build, dispatch, questionnaire, database code), and who reads it (main session, a writer, a read-only agent). A rule loads only where its context holds.

Maintainer, 2027-01-02, on what stays in startup (KIT-D255): "There are some things like how to use claude-kit's query API and filing tickets, etc. That has to be in startup in some capacity. The big ones, but everything else needs to be a drill-in effort or a directive to drill in before doing a certain kind of work."

HANDOFF 2 (Sonnet 5.6). Landed: 5ecab6fb (other writer's contract edit), 6d47aaa9 (startup contract 31k to 2.2k chars; full text docs/rules/contract.md), 175c6d96 (orientation budget 9500 to 6500 with notice lists cut; budget line adds the last session's whole first request; published), docs/rules/table.tsv (one row a SECTION, not a rule). Measured GrooveGrid headless: 69638 before, 66808 after hooks with the OLD installed contract; new composed file costs 10460 tokens less (38547 vs 28087, safe-mode append runs). NOT done: (1) run node <runtime>/current/bootstrap.mjs to install the new contract (it also unifies memory for two projects); (2) tier the standing-rules block (hooks/lib/rule-block.mjs, 6.4k chars, agents/*.md copies): tier 1 is 8.6k against 6k; tier-2 delivery by hook first; RapidGame rules to frameworks/rapid-game.md; (3) one row a rule table, then q rules and one file a topic (KIT-T2747); (4) housekeeping reminders 2k to counts (session start test is parity with JavaScript); (5) refusal boilerplate once a session. search-adoption.test.mjs 'orient prints the q search cheat-sheet' fails (it runs legacy orient.mjs, which another writer has uncommitted).

## History
- [2027-01-02 05:48] (created) bug — A clean session starts at 78k tokens while the startup budget line reports 19,347 of 25,000.
