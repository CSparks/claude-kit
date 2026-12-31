# The old JavaScript hooks

For reference only: nothing runs these files. The resident Rust service in `rust/crates/hook-service` answers every Claude Code
event, and `hooks/hooks.json` loads only its module, `hooks/service-module` (KIT-T2283). A change here changes no session.

- A text elsewhere that names `hooks/<name>.mjs` means the file here when `hooks/` no longer holds it.
- `hooks.json` is the wiring these hooks had, `settings.recommended.json` the settings of an install without the plugin.
- The parity tests of the Rust crates run these scripts beside their ports and read the wiring from here. A script is found with
  `hookFile(name)` of `lib/hook-file.mjs`: here first, else in `hooks/`.
- What a script, the server, the Codex hooks or a Rust program still loads stays in `hooks/` and `hooks/lib/`; files here import it
  from `../`. That is why the question, dispatch and closing-reply gates, `pre-write.mjs` and `ingest-data.mjs` are not here.
- The ordinary test run leaves this folder out. One test by hand: `node hooks/legacy/<name>.test.mjs`.

## What answers now

The names of the Rust hooks, with their events and tools, are in `rust/crates/hook-core/src/wiring.rs`.

| Script | Rust crate |
| --- | --- |
| `agent-roster.mjs` | `hook-agent-roster` |
| `asked-capture.mjs` | `hook-riders` |
| `asked-gate.mjs` | `hook-asked-gate` |
| `big-ask-nudge.mjs` | `hook-big-ask-nudge` |
| `blocks-hit-check.mjs` | `hook-riders` |
| `branch-guard.mjs` | `hook-branch-guard` |
| `broken-crate-notice.mjs` | `hook-broken-crate-notice` |
| `broker-agent-tag.mjs` | `hook-broker-agent-tag` |
| `broker-log-gate.mjs` | `hook-broker-log-gate` |
| `broker-wait-gate.mjs` | `hook-broker-wait-gate` |
| `broker-wait-release.mjs` | `hook-broker-wait-gate` (`release.rs`) |
| `build-wrap.mjs` | `hook-build-wrap` |
| `capability-stale-notice.mjs` | `hook-riders` |
| `capture-prompt.mjs` | `hook-capture-prompt` |
| `check-fault-notice.mjs` | `hook-riders` |
| `claims-release-gate.mjs` | `hook-claims-release-gate` |
| `code-graph.mjs` | none: retired, nobody read its map |
| `commit-gate.mjs` | `hook-commit-gate` |
| `commit-stamp.mjs` | `hook-commit-stamp` |
| `compat-core.mjs` | the launcher: `hook-service` |
| `compat-run.mjs` | the launcher: `hook-service`, reached through `hooks/service-module/module.js` |
| `context7-ledger.mjs` | `hook-context7-ledger` |
| `crate-check.mjs` | `hook-crate-check` |
| `framework-drift-stop.mjs` | `hook-framework-drift-stop` |
| `framework-pin.mjs` | `hook-framework-pin` |
| `gate-digest.mjs` | `hook-gate-digest` |
| `git-pull-hydrate.mjs` | none: `kit-cache-watch` keeps the database level with the files |
| `habit-reminder-notice.mjs` | `hook-riders` |
| `hand-write-detect.mjs` | `hook-hand-write-detect` |
| `handback-directive.mjs` | `hook-handback-directive` |
| `holder-beat.mjs` | `hook-holder-beat` |
| `housekeeping.mjs` | `hook-housekeeping` |
| `hydrate-cache.mjs` | none: `kit-cache-watch` keeps the database level with the files |
| `idle-stop-gate.mjs` | `hook-idle-stop-gate` |
| `jscpd.mjs` | none: retired, no agent saw its findings |
| `kit-bug-dispatch-gate.mjs` | `hook-kit-bug-dispatch-gate` |
| `landed-notice.mjs` | `hook-landed-notice` |
| `legacy-freeze-gate.mjs` | `hook-legacy-freeze-gate` (Edit, Write), `hook-hand-write-detect` (shell) |
| `license-guard.mjs` | `hook-license-guard` |
| `lint.mjs` | none: retired, no agent saw its findings |
| `live-sessions.mjs` | library of tree-liveness and orient |
| `orient.mjs` | `hook-orient` |
| `orient-unbounded.mjs` | part of orient: `hook-orient` |
| `orphan-reaper.mjs` | `hook-orphan-reaper` |
| `plan-exit-gate.mjs` | `hook-plan-exit-gate` |
| `plan-notice.mjs` | `hook-plan-notice` |
| `progress.mjs` | `hook-progress` |
| `progress-store.mjs` | library of progress and orient: `hook-progress` |
| `python-stdin-gate.mjs` | `hook-python-stdin-gate` |
| `query-gate.mjs` | `hook-query-gate` |
| `question-brief-audit.mjs` | `hook-question-brief-audit` |
| `question-brief-replay-fixtures.mjs` | test data |
| `question-gates.mjs` | `hook-question-gates` |
| `receipt-note.mjs` | `hook-receipt-note` |
| `registry-guard.mjs` | `hook-registry-guard` |
| `reply-shape-notice.mjs` | `hook-riders` |
| `resume-check.mjs` | `hook-resume-check` |
| `review-lapse.mjs` | `hook-review-lapse` |
| `row-tag.mjs` | `hook-row-tag` |
| `rules-start.mjs` | `hook-rules-start` |
| `search-telemetry.mjs` | `hook-search-telemetry` |
| `shell-checks.mjs` | the shared process of the shell checks: `hook-service` |
| `shell-checks-harness.mjs` | test harness |
| `shell-writes.mjs` | `hook-shell-writes` |
| `source-shell-gate.mjs` | `hook-destructive-gate`, `hook-hand-write-detect` |
| `store-shell-gate.mjs` | `hook-hand-write-detect` |
| `subagent-gate-guide.mjs` | `hook-subagent-gate-guide` |
| `successor-gate.mjs` | `hook-successor-gate` |
| `sync-data.mjs` | `hook-sync-data` |
| `test-exe-in-place-gate.mjs` | `hook-test-exe-in-place-gate` |
| `tool-write-record.mjs` | `hook-tool-write-record` |
| `tree-delete-gate.mjs` | `hook-destructive-gate` |
| `tree-liveness.mjs` | `hook-tree-liveness` |
| `uat-due-notice.mjs` | `hook-riders` |
| `upstream-gate.mjs` | `hook-upstream-gate` |
| `wait-poll.mjs` | `hook-wait-poll` |
| `web-ui-ensure.mjs` | none: retired, `hook-service` serves the web page |
| `workflow-gate.mjs` | `hook-workflow-gate` |
| `workspace-crate-guard.mjs` | `hook-workspace-crate-guard` |
| `worktree-guard.mjs` | `hook-worktree-guard` |

## Libraries

`lib/`: active-inbox, asked-detect, asked-scan, auto-review, awk-program, batch-continue, blocks-hit, branch-ops, broker-dir,
broker-wait-state, build-tree, chain-producer, claims-release-match, cmake-test-exe, code-route, codex-rollouts, codex-writes,
commit-agent-claims, commit-files, commit-message, commit-spec, commit-staged-patch, crate-coverage, crate-embeds,
crate-target-guard, data-sync-alert, data-sync-report, data-sync, delete-judge, directive, directory-delete, framework-pin,
git-grep-revision, git-locks, gitlinks, grep-tool-command, grep-tool-note, hand-write-timeout, heredoc, hit-path-variables,
hook-entries, hook-records, in-place-test-runs, index-answerable, landed-since-reply, legacy-git, legacy-refs, legacy-shell,
lessons-digest, limit-end, live-agents, live-writers, long-waits, loop-search, message-file-owner, one-file-search, open-work,
orient-budget, pin-cite, pin-restore, pipe-tree-search, process-reaper, process-tree, push-drift, push-hooks, push-pins,
python-stdin, q-miss, question-audit, question-audits, read-only-line, real-store, redirect-operands, redirect-writes,
refused-call, refused-habits, registry-target, registry-write, restore-tree-call, restored-content, riders, run-credits,
runaway, rust-lint, search-outside, search-targets, settle-writes, shell-claims, shown-summary, source-shell-advice,
store-prose-route, store-search, store-shell-write, stuck-hooks, submodule-moves, sync-data-fixture, task-kill, tree-delete,
unchecked-writes, upstream-policy, workflow-lint.

`lib/framework-drift/`: census, discover, git-dir-check, landed, repo-config-check, safe-git, session-writes, state,
unfinished.

`lib/framework-pin/`: consumers, delta, fetch, forecast, hook-wiring, render, state, submodule, trusted-origin.

`lib/orient/`: agents, brief-misses, common, decisions, framework-drift, notices, prior-work, record, red-by-design,
ruled-not-built, rulings, scope-summary, screenshot-feedback, signed-not-built, work, worktree.

`lib/shared-run/`: check-sandbox, lanes, merge, run-shared.

Beside them lie the 182 tests that covered only what is here.
