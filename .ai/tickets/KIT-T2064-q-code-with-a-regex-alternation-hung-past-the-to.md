---
id: KIT-T2064
title: q code with a --regex alternation hung past the tool time limit for a pits-compression agent on 2026-12-17 while the machine was loaded…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T00:24:54Z
updated: 2026-12-18T00:51:02Z
---

## Description
q code with a --regex alternation hung past the tool time limit for a pits-compression agent on 2026-12-17 while the machine was loaded (other projects building); the exact command was not recorded in the hand-back. Root cause unknown: find whether q code has no time limit of its own on an on-demand scan or a regex over the index, and give it one that ends with a clear message instead of hanging.

kit-bug-shape: cap:bug:q-code-with-a-regex-alternation-hung-past-the-to:60d90654
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-18 00:24] (created) bug — q code with a --regex alternation hung past the tool time limit for a pits-compression agent on 2026-12-17 while the machine was loaded…
- [2026-12-18 00:25] (status) todo → doing
- [2026-12-18 00:34] (comment) @claude: Cause, two parts. (1) q code|sym|file go to one resident q server per index cache dir, shared by every session on the ma (full comment #1 in ## Notes)
### comment #1 [2026-12-18 00:34] @claude
Cause, two parts. (1) q code|sym|file go to one resident q server per index cache dir, shared by every session on the machine; it answers one request at a time (q-server.mjs queue) and each request refreshes the index first; the client (q-client.mjs ask) waited for the reply with no time limit, so under load a call queued behind other sessions' refreshes and searches waited without end. (2) A --regex alternation with any branch lacking a 3-character literal (e.g. 'O2\b', 'cfg\((unix|...)') gets no trigram prefilter, so every indexed file body is loaded and every line regex-matched, with no time limit (an on-demand --dir scan's matching phase likewise; only its listing had a 20 s budget). Evidence: the pits-compression transcripts hold q calls of 31-188 s under load (16 over 30 s with --regex alone), none recorded as the hang itself. Fix: new scripts/q-time-limit.mjs; the client leaves a server that has not answered within 20 s (CLAUDE_KIT_Q_SERVER_WAIT_MS), prints 'q: no answer from the q server in 20 s (it answers one query at a time for every session on this machine); answering here instead' and answers in-process; codeVerb stops matching at 60 s (CLAUDE_KIT_Q_BUDGET_MS) and prints 'STOPPED at the 60 s query limit after N of M candidate files: the hits below are partial and a missing hit proves nothing; narrow with --path, --lang or a longer literal', with no 'No hits' advice. New scripts/q-time-limit.test.mjs 3 cases: the query-limit case and the silent-server case failed on the old code (the second hung until the test's 60 s kill). Not bounded: the index refresh before matching, and one pathological regex on one long line.
- [2026-12-18 00:35] (landed) 3e4d3f96 q code ends within its time limits and says so: the client leaves a busy server after 20 s, matching stops at 60 s (impl
- [2026-12-18 00:41] (landed) 40ebe27f q code's query limit covers the index refresh and file loading; the q server skips a request whose caller already left (
- [2026-12-18 00:51] (status) doing → review
- [2026-12-18 00:51] (landed) 2d660604 The q time limits and the queue-wait filing to review; four more hand-write check stalls added to their ticket (implemen
- [2026-12-18 01:00] (comment) @claude: Second commit: the 60 s query limit now starts before the index refresh and the candidate load (the steps a regex with n (full comment #2 in ## Notes)
### comment #2 [2026-12-18 01:00] @claude
Second commit: the 60 s query limit now starts before the index refresh and the candidate load (the steps a regex with no prefilter spends longest in; the refresh itself cannot be cut short, only counted), and the q server skips a queued request whose client has already closed its socket. Checked: the in-process fallback cannot hang on the server's index lock, because q-lock bounds every lock wait (10 s, 750 ms with a cache). Not checked: the skip has no test of its own (a busy server cannot be staged reliably), and the 20 s server wait is unmeasured; a search the server is already running is then run again here.
