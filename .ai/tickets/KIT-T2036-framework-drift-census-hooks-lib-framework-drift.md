---
id: KIT-T2036
title: framework-drift census (hooks/lib/framework-drift/safe-git.mjs, 8d4e1579): turning off fsmonitor and hooks leaves other repo-config…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:41:15Z
updated: 2026-12-17T19:41:15Z
---

## Description
framework-drift census (hooks/lib/framework-drift/safe-git.mjs, 8d4e1579): turning off fsmonitor and hooks leaves other repo-config programs that git status or diff can run (filter.* drivers, diff textconv, attribute-driven drivers), so a name-matched foreign sibling can still run a program at session start; run git only in registered checkouts, or refuse a repo whose config defines any command-valued key, or ignore repo-local config (automated security review 2026-12-17, high; second round on the census)

kit-bug-shape: cap:bug:framework-drift-census-hooks-lib-framework-drift:286afbe4
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The census runs git only where every config file git would read for the checkout holds allowlisted plain keys and no include (an allowlist, so the class of repo-defined programs is closed by construction); a sibling whose config sets a filter driver, a textconv, an fsmonitor, a pager, an alias or an include is listed unverified and creates no marker file

## Plan
1.

## Notes
Why the class is closed: git runs repository-defined code only through the repository's config (filter, textconv, diff.external, fsmonitor, pager, alias, merge driver, remote helper, submodule update, an include of any of these). Attribute files only name a driver whose command lives in config. So the census reads each config file git would read (config, config.worktree, commondir's config) with its own parser, no git call, and runs git only when every key is on an allowlist of plain keys (core layout and line-ending keys, remote url/fetch, branch remote/merge, submodule url/active, user, init, pull, push, extensions) and none is an include; anything unparsed or unknown makes the folder 'unverified, not read'. An unknown future key is refused by default instead of needing to be thought of. The earlier command-line flags (fsmonitor off, empty hooks folder) stay as depth. On this machine all 16 framework checkouts pass (their configs are plain; branch.*.vscode-merge-base was added to the allowlist from evidence). Residual: none known inside git status, git log and git stash list; a checkout the user owns and a hostile one are treated alike. Tests: framework-drift-hostile 32 (controls prove a plain git status runs a filter and an fsmonitor in the fixtures), framework-drift 23, framework-drift-stop 9, orient-framework-drift 6.

## History
- [2026-12-17 19:41] (created) bug — framework-drift census (hooks/lib/framework-drift/safe-git.mjs, 8d4e1579): turning off fsmonitor and hooks leaves other repo-config…
- [2026-12-17 19:45] (comment) criterion added: The census runs git only where every config file git would read for the checkout holds allowlisted plain keys and no include (an allowlist, so the class of repo-defined programs is closed by construction); a sibling whose config sets a filter driver, a textconv, an fsmonitor, a pager, an alias or an include is listed unverified and creates no marker file
- [2026-12-17 19:45] (comment) ticked: The census runs git only where every config file git would read for the checkout holds allowlisted plain keys and no include (an allowlist, so the class of repo-defined programs is closed by construction); a sibling whose config sets a filter driver, a textconv, an fsmonitor, a pager, an alias or an include is listed unverified and creates no marker file
