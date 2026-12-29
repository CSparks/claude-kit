---
id: KIT-T2427
title: Red on main: hook-subagent-gate-guide tests a_plain_repo_gets_the_rules_the_report_rule_and_the_guide_in_order and…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T04:12:44Z
updated: 2026-12-27T04:12:44Z
---

## Description
Red on main: hook-subagent-gate-guide tests a_plain_repo_gets_the_rules_the_report_rule_and_the_guide_in_order and a_tracked_manifest_gives_the_whole_cargo_prefix fail at HEAD (9520 and 9470 bytes against a ceiling of 9323); the subagent start notice has grown past its limit again (regression of KIT-T2190). Do not raise the ceiling; shorten the notice.

kit-bug-shape: cap:bug:red-on-main-hook-subagent-gate-guide-tests-a-pla:d05fbec9
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-29: hooks/legacy/subagent-guide-size.test.mjs is red too: plain repo 9357 bytes and Cargo repo 9348, at most 9323 (1 byte of each is the KIT-T2559 rule wording; the rest was already over).

Guide shortened, limit unchanged at 9323 bytes. Plain repo 9357 -> 9160, Cargo repo 9348 -> 9139 (163 and 184 bytes of room). `mv` is now named beside `cp`. Each sentence changed, before -> after:

1. Table title: "... CALL THIS INSTEAD (one line per intent) ===" -> "... CALL THIS INSTEAD ==="
2. "(q scans any file, indexed or not); never a shell grep, rg, awk or sed." -> "(indexed or not)." (the ban is the first standing rule, in the same message and in every agent definition)
3. "inside a shell command `q lines ...`" -> "in a shell command `q lines ...`"
4. "or the Read tool with offset and limit on that file." -> "or Read it with offset and limit."
5. "A tree, directory or glob:" -> "A tree or glob:"
6. "A `builds --run` call carries your writer name in front:" -> "`builds --run` takes your writer name in front:"
7. "Paste before any cargo or `builds --run` command, no git in that call:" -> "Paste before any cargo or `builds --run` command:" (the git-call line in the same guide says a git call goes alone, never after `export`)
8. "search it in a call after the one that wrote it" -> "search it in a later call"
9. "then Read that copy." -> "then Read it."
10. "A test call's exit status:" -> "A test's exit status:"
11. "A baseline is never a stash of the shared tree:" -> "Never stash the shared tree for a baseline:"
12. "A gate that stopped reasonable work is recorded:" -> "Record a gate that stopped reasonable work:"
13. "just send it, no `builds --wait`, poll or sleep." -> "just send it, no `builds --wait`." (standing rule "No waiting loops ... never sleep, poll" says it)
14. "Matching builds share one compile (Rust runner), others queue" -> "Matching builds share one compile, others queue"
15. "Receipts of waits and Rust runner builds:" -> "Wait and Rust runner build receipts:"
16. "Edit source only with Edit and Write, never `node -e`, heredoc, `>` or `cp` on a repo path (`target/` apart), auto mode or not." -> "Edit source only with Edit/Write, never `node -e`, heredoc, `>`, `cp` or `mv` on a repo path (`target/` apart), auto mode too."

The script that syncs the agent definitions found the replacement table by its whole title, so a changed title left the old table above the new one; it now finds the table by the title up to the question mark, with a test.

## History
- [2026-12-27 04:12] (created) bug — Red on main: hook-subagent-gate-guide tests a_plain_repo_gets_the_rules_the_report_rule_and_the_guide_in_order and…
- [2026-12-27 04:16] (comment) @claude: @claude: fixed. 9312 bytes (plain) and 9262 (Cargo) against 9323; hook-subagent-gate-guide 9 passed, agent-gate-guide 27 (full comment #1 in ## Notes)
### comment #1 [2026-12-27 04:16] @claude
@claude: fixed. 9312 bytes (plain) and 9262 (Cargo) against 9323; hook-subagent-gate-guide 9 passed, agent-gate-guide 27, subagent-guide-size 7. Headroom is 11 bytes: the next standing rule turns it red again. Durable fix not built: send the rule block to a subagent as its own message, as session start already does (KIT-D201).
