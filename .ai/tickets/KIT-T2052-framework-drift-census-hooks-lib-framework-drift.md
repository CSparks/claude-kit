---
id: KIT-T2052
title: framework-drift census (hooks/lib/framework-drift/safe-git.mjs and discover.mjs, aa2d8d2d, the registered-only design Chris chose): review…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T21:22:06Z
updated: 2026-12-17T21:22:06Z
---

## Description
framework-drift census (hooks/lib/framework-drift/safe-git.mjs and discover.mjs, aa2d8d2d, the registered-only design Chris chose): review round four, two findings: (1) the config allowlist check was dropped for registered checkouts, so a registered checkout whose config holds a filter driver or include runs it; keep the allowlist as depth for every checkout; (2) any folder named like the framework inside a registered project is trusted, so a stray clone there runs git; trust <project>/<name> only when it is a real submodule of that project (.gitmodules lists it and its git dir points into the project's modules folder) (automated security review 2026-12-17, high and medium)

kit-bug-shape: cap:bug:framework-drift-census-hooks-lib-framework-drift:d3a7b3d9
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The config allowlist applies to every checkout; only a real submodule of a registered project is trusted

## Plan
1.

## Notes
Both findings closed. Every path to git now needs registration AND an allowlisted config. (1) safe-git.mjs verifiedGitDir checks every config file git would read against inertConfig (repo-config-check.mjs, restored from before aa2d8d2d) for registered and unregistered alike; a registered checkout that fails is listed "unverified, not read" on its own census line and git never runs in it. (2) discover.mjs trusts <project>/<name> only when the project .gitmodules lists the path and the folder .git file points into the project .git/modules/<name>; a stray clone, a replaced folder, a pointer elsewhere, or an unlisted folder is not registered, listed not read. A registered project itself (named in the registry) stays trusted. Real machine (read only): 6 checkouts read, 0 unverified, 9 listed not read. Tests: framework-drift-hostile 37 (each trap in a registered checkout, five submodule cases), repo-config-check 21 (allowlist table), framework-drift 24, framework-drift-stop 9, orient-framework-drift 6; the older fixtures now build real submodules (submoduleOf in test-harness).

## History
- [2026-12-17 21:22] (created) bug — framework-drift census (hooks/lib/framework-drift/safe-git.mjs and discover.mjs, aa2d8d2d, the registered-only design Chris chose): review…
- [2026-12-17 22:01] (comment) criterion added: The config allowlist applies to every checkout; only a real submodule of a registered project is trusted
- [2026-12-17 22:01] (comment) ticked: The config allowlist applies to every checkout; only a real submodule of a registered project is trusted
