---
id: KIT-T2253
title: pre-write comment-narration judges an Edit fragment alone, so comment-shaped text inside a string literal (test fixture data) is refused…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T09:27:04Z
updated: 2026-12-24T09:41:15Z
---

## Description
pre-write comment-narration judges an Edit fragment alone, so comment-shaped text inside a string literal (test fixture data) is refused when the fragment starts mid-string; the magic-number scan already resolves fragment state (KIT-T966), the comment checks do not (met while fixing KIT-T2247)

kit-bug-shape: cap:bug:pre-write-comment-narration-judges-an-edit-fragm:45a3398d
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Comment-shaped text inside a JS or TS string passes from a mid-string Edit; a real narrating comment is still refused; an unresolved state keeps the old behaviour

## Plan
1.

## Notes
Landed e4f8d5c1. The comment checks (narration and block length) read a fragment with string and regex contents blanked against the whole post-edit file, so comment-shaped string data is no comment, on a mid-string Edit and on a Write of a multi-line template. The fragment-state resolver of KIT-T966 is the only one (fragmentView in hooks/pre-write.mjs). The scanner moved to hooks/lib/code-only.mjs (file-length restructure). Kept as before: an unknown place (stale old_string, multi-site replace_all, unreadable file), a lost scan, and every language but js jsx mjs cjs ts tsx (a Rust lifetime tick or a shell heredoc apostrophe would hide real comments), TOML included. Tests by file: pre-write-comment-string 14 (5 red before the change), pre-write-comment-state 7, comment-gate 67, pre-write 80, pre-write-magic-write 13, pre-write-jsx-text 22, pre-write-unchecked 15. Not covered: string data in Rust, Python, shell and other non-JS languages is still judged as a comment.

## History
- [2026-12-24 09:27] (created) bug — pre-write comment-narration judges an Edit fragment alone, so comment-shaped text inside a string literal (test fixture data) is refused…
- [2026-12-24 09:40] (landed) e4f8d5c1 pre-write judges comment-shaped string data as data, not as a comment (implements KIT-T2253)
- [2026-12-24 09:41] (comment) criterion added: Comment-shaped text inside a JS or TS string passes from a mid-string Edit; a real narrating comment is still refused; an unresolved state keeps the old behaviour
- [2026-12-24 09:41] (comment) ticked: Comment-shaped text inside a JS or TS string passes from a mid-string Edit; a real narrating comment is still refused; an unresolved state keeps the old behaviour
- [2026-12-24 09:41] (status) todo → review
