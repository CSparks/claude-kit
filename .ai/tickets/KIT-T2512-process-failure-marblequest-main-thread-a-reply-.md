---
id: KIT-T2512
title: PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T1887, KIT-T1927, KIT-T2250, KIT-T2020]
files: []
supersedes:
superseded_by:
created: 2026-12-28T17:51:18Z
updated: 2026-12-28T17:51:18Z
---

## Description
Stop gate prose-ask (KIT-T1151, GG-D088) blocked: You'll get the enemy attacks first, so you can tell me if the new direction sounds right before the rest is finished.

kit-bug-shape: process-failure:prose-ask:bd9db1e2-13d0-4110-b876-1b6283c30293
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same shape as KIT-T1887, KIT-T2020, KIT-T2250, KIT-T2289, KIT-T2505 (also KIT-T1298, KIT-T1640). Root cause: the reply was not dry-run; two reminders already exist (the written scan list and the prompt-time closing-reply line, KIT-T2020) and did not prevent it. No code change. The Stop gate runs after the reply is on screen. KIT-T1927 says no hook runs before assistant text is shown: that is out of date. Claude Code's hook docs (code.claude.com/docs/en/hooks.md, read 2026-12-28; CLI here 2.1.358) list MessageDisplay: runs for each batch of lines before the terminal renders it, and hookSpecificOutput.displayContent replaces the on-screen text; display only (transcript and the model keep the original, verbose mode shows it); it cannot block; the terminal waits for it; 10 s default timeout, original shown on failure. NEEDS CHRIS: whether the kit may change what he sees. Option A: a display-time check that replaces a line asking him something in prose (hard phrases only) with a short bracketed note; cost: a hook on every reply batch, new event wiring in hook-core (shared), and a wrong match hides real text from his screen. Option B: the same hook only marks the line, hiding nothing; he still reads the ask. Option C: leave as is, the Stop gate and reminders. Not verified: whether the event runs in the app he uses (the docs name the terminal and SDK runs), and matching across batches (quoted text and code exemptions).

Coordinator's reversible choice (not a decision of Chris): option C, leave what he sees unchanged; neither display option is built. It can be taken up again if he asks.

## History
- [2026-12-28 17:51] (created) bug — PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
- [2026-12-28 17:56] (landed) f0f78449 Store: why the reply check cannot catch an ask before it shows, and the choice it needs (implements KIT-T2512)
