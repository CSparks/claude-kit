---
id: KIT-T2667
title: SendMessage to an agent with edits in flight is refused (check resume) and the sender has to try again by hand: on 2026-12-31 a message to…
type: feature
status: review
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T16:59:29Z
updated: 2026-12-31T17:33:31Z
---

## Description
SendMessage to an agent with edits in flight is refused (check resume) and the sender has to try again by hand: on 2026-12-31 a message to ae8be7830093d93f9 was refused 4 times in 20 minutes because one framework file's edits kept waiting behind builds, and a second worker stood still for it. Wanted: keep the refused message and deliver it by itself at the agent's next tool round after its edits are in, or at its hand-back; tell the sender it is kept.

kit-bug-shape: cap:feature:sendmessage-to-an-agent-with-edits-in-flight-is-:98f7e568
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built 2026-12-31 (rust/crates/hook-resume-check/src/kept.rs). A hook can deliver at the next tool round: words a PostToolUse hook adds reach the subagent with the answers of the round and cancel no call that waits, which a sent message does. So a message refused for edits on their way is kept, the sender is told so and not to send it again, and the agent gets it when its next round ends, or at its hand-back or stop, which waits for it once. It leaves the store only when the transcript of the agent holds it, else it comes again after 60 s. An agent stopped before that gets it when resumed. A message that is no plain text is refused as before. Tests: hook-resume-check/tests/kept.rs (6) and open_batch.rs.

Added: a message to an agent the session was told has ended, after its last call, always goes out, since a killed agent can leave an edit mark behind and the message is what resumes it. In the 8 real stops no killed agent had an unanswered call in its transcript; whether a mark stayed was not checked. Checked on a real subagent transcript: words of PostToolUse hooks are written there (483 rows), so the proof of delivery works. Tests now 7.

Live since runtime 7d086a47. Not yet seen on a real held message in the live runtime.

## History
- [2026-12-31 16:59] (created) feature — SendMessage to an agent with edits in flight is refused (check resume) and the sender has to try again by hand: on 2026-12-31 a message to…
- [2026-12-31 17:33] (status) todo → review
