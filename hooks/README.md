| `PreToolUse` (Bash|PowerShell) | source-shell-gate | **`source-shell-write`** — BLOCK a shell write of a source file (redirect, tee, mv/rm/cp, `sed -i`, `perl -i`, PowerShell cmdlet, `node -e`, a heredoc or scratch script that writes a source path) because only Edit and Write run pre-write's length, comment and literal checks (KIT-T648). Temp files, build output (`target/`, `node_modules/`), data files and tool-generated output pass. The shell twin of pre-write's code checks. Moving EXISTING lines between files (a file split) is the kit verb `move-lines <source> <ranges>=<dest> ... [--append] [--dry-run]` (`scripts/move-lines.mjs`, shim `bin/move-lines`, KIT-T1155): the gates treat it as a kit verb (`KIT_TOOL`), it moves the lines verbatim, refuses a result over the hard file-length limit, and re-reads every file it wrote to prove an empty sorted line diff. `q gates source` prints the rule. |
# Hooks library

Portable **Node** enforcement hooks — the layer that makes the workflow
non-skippable, installed globally by `bootstrap.sh` but **opt-in-aware** (each
exits immediately unless the repo has `.ai/`, so they never interfere with
unadopted projects). Hooks are also inert under any registry `excluded` root (KIT-T447),
enforced in `compat-run.mjs` before a hook script runs.

The plugin wiring is dual-host. `hooks/hooks.json` launches every handler through
`compat-run.mjs`: Claude Code receives its original payloads and output unchanged;
Codex gets per-file `apply_patch` fanout and the structured output required by its
tool, compaction, subagent, and stop hooks. Codex sets `CLAUDE_PLUGIN_ROOT` for
compatibility, so the same committed commands resolve on both hosts.

## Why Node, not bash
OS-shell hook scripts aren't portable and broke in practice (Windows/MSYS +
Python path handling, and a `python - <<heredoc` bug that ate its own stdin and
silently disabled a check). Node runs the same on every machine. Each hook reads
the tool payload from stdin, decides, and exits (`exit 2` = block, `0` = allow).

## The hooks
| Event | Hook | Does |
| --- | --- | --- |
| `SessionStart` (every source) | rules-start | Print the standing-rules block (`lib/rule-block.mjs`) whole, once, as a message of its own on startup, resume, clear and compact (KIT-D201), so it and the orientation each fit the per-message limit. Its registration passes `--rules-apart` to orient and gate-digest, which then leave the block out; a session started from an older registration passes no flag and keeps getting the block from them. A block that cannot be loaded prints `!! STANDING RULES NOT PRINTED`. |
| `SessionStart` | orient + housekeeping | Inject the on-disk record (`.ai/` ROADMAP + DECISIONS + SESSION + recent commits + **in-flight delegated agents**) so a fresh/compacted session resumes cold; surface any due weekly reviews + project gaps. |
| `PreToolUse` (Edit\|Write) | pre-write | Code-quality gates on source; **doc files** get a broken-link check instead of magic-number/etc; license/meta + data files skip. |
| `PostToolUse` (Edit\|Write) | lint + jscpd + ingest-data | Language-aware linters (ruff/clippy/eslint/…) + copy-paste detection (advisory — never block). **ingest-data** incrementally syncs the SQLite cache for the edited `.ai` store immediately, so a same-turn query sees the change (KIT-T026; fail-open). |
| `PostToolUse` (Task\|Agent) + `SubagentStop` | agent-roster | Append each delegated subagent (task, scope, handle, status, its `model` — KIT-T179 — its `job` (`[job: <name>]` in the brief) and cost where the payload carries it: `resolvedModel`, `durationMs`, `tokens`, `toolCalls` from the Agent tool_response and the SubagentStop `agent_transcript_path`; summarised by `scripts/dispatch-outcomes.mjs`, KIT-D080 — plus its `isolation` + `targetRoot` — which tree it lands in, KIT-T177) to the durable roster `.ai/agents.jsonl`, and mark its completion — so a clear/compact mid-delegation never orphans the work; orient replays it on resume (KIT-T014; fail-open, never blocks a delegation). A dispatch row arriving AFTER its own `SubagentStop` (synchronous delegations report in that order) keeps the terminal status instead of resurrecting the agent. |
| `PostToolUse` (`mcp__*context7*`) | context7-ledger | Append one JSONL row (`ts`, `tool`, library/query extract) per **metered** context7 call to `~/.claude/context7-ledger.jsonl`, so paid docs spend is answerable from disk (KIT-T182/KIT-D055). Deliberately **not** `.ai/`-gated — the quota is per-machine, so the ledger is too. Also warns (stderr, never blocks) when the library is already covered by a doc in `research/README.md`'s index. |
| `PreToolUse` (Write\|Edit) | tree-liveness | **`tree-liveness`** — WARN (stderr, exit 0) before a Write/Edit to a file in a repo OTHER than this session's when that repo looks LIVE (KIT-T219): a commit newer than 30 min (`CLAUDE_KIT_LIVE_TREE_MINUTES`) or dirty paths absent from this turn's writes ledger (KIT-T106). The other session's next commit scoops half-written edits. One warning per foreign repo per turn; fails open. Escape: `[allow-live-tree: reason]` in the prompt / `CLAUDE_KIT_ALLOW_LIVE_TREE=1`. |
| `PreToolUse` (Bash\|PowerShell\|Grep) | query-gate | Retrieval gate: a text-tool search of the `.ai` store, a tree-wide source search or a Bash pattern search of one named file is refused and answered with the exact `q` command (`q code <text> --dir <file>`; reads stay `Read`, `cat`, `head`). Every refusal prints one `USE:` line under the refused command with the call for that intent (a pattern in one file: the Grep tool on it; an excerpt: the Read tool with the offset and limit asked for; a saved run output: `builds --result <run id>` or Read; a tree: `q code`; a store item: `q show <id>`), and a grep, rg, awk or `sed -n` naming a shell loop variable that ranges over a glob or file list (`for f in agents/*.md; do grep -c x "$f"; done`) is refused with `q code <text> --path <dir>` and the Grep tool with a glob (lib/loop-search.mjs, KIT-T1723). The agent definitions open with the same four-line table (`REPLACEMENT_TABLE`, lib/agent-gate-guide.mjs, KIT-T1720). The Grep tool is judged as the `rg` it is (a named file passes, a directory or no path is discovery), so it is no way around a block. Logs, build output and gitignored files: `q code <text> --dir <path>`. |
| `PreToolUse` (Bash\|PowerShell) | store-shell-gate | **`store-shell-write`** — BLOCK a shell write of the `.ai` work store (redirect, mv/rm/cp, `sed -i`, PowerShell cmdlet, `node -e`, a heredoc or scratch script that writes a store path) and name the verb that does it: `t new/status/tick/notes`, `t decide`/`t revise`, `cap`/`t triage`, `t session --fix/--drop`, `t move`. The Write/Edit twin is pre-write's `store-write`. |
| `PreToolUse` (Bash\|PowerShell) | tree-delete-gate | **`tree-delete`** — BLOCK `rm`/`rmdir`/`del`/`Remove-Item` inside a checkout a live broker daemon owns; names `broker.mjs clean <path> \| --pycache` for untracked leftovers and a `*** delete` patch for tracked files. Build output (`target/`, `node_modules/`) and `.git` are not judged. |
| `PreToolUse` (Bash\|PowerShell) | license-guard | Block `npm install` / `cargo add` of a GPL/LGPL/AGPL/unlicensed dependency (KIT-T022). Looks up the package license via the registry; fails open if offline. Escape: `[allow-license: reason]` or `CLAUDE_KIT_ALLOW_LICENSE=1`. Nudges to update `THIRD_PARTY_LICENSES` on permissive adds. |
| `PreToolUse` (Bash\|PowerShell) | upstream-gate | **`upstream-policy`** — BLOCK `gh pr create`, `gh issue create`, `gh pr comment`, `gh issue comment` and `git push` aimed at a repo whose owner is not the account of record (`CSparks`; override with `CLAUDE_KIT_OWN_OWNERS=a,b`) until the command carries `[upstream-policy-read: <url or path>; ai-allowed: yes\|no]` (KIT-T395; bevyengine/bevy#26045 was closed for an AI trailer and AI prose). `ai-allowed: no` also blocks when the pending commits (HEAD not on any branch of the target remote) or the command text carry a Claude trailer or AI attribution. Target = `-R/--repo`, `GH_REPO`, a PR/issue URL, else the gh default remote (`gh-resolved`, upstream > github > origin); push = the named or default remote. Runs in unadopted repos too (a fork checkout is not adopted). |
| `PreToolUse` (Write\|Edit\|Bash\|PowerShell) | registry-guard | **`registry-write`** — BLOCK a Write, Edit or shell write of the machine registry `~/.claude/claude-kit-projects.json` (KIT-T2080): it names the backup roots land-patch trusts, the kit data root and the excluded trees, so only the maintainer changes it, outside an agent session. A read passes; no exclusion. |
| `PreToolUse` (Bash\|PowerShell) | worktree-guard | **`worktree-stash`** — BLOCK `git stash` (any subcommand) in a linked worktree (KIT-T233): `refs/stash` lives in the COMMON git dir, so every worktree shares ONE stack and parallel agents pop each other's entries. Baseline with `git diff > file` + checkout, or a WIP commit on the worktree branch. Escape: `[allow-stash: reason]` / `CLAUDE_KIT_ALLOW_STASH=1`. **`worktree-cwd`** — WARN (stderr, exit 0) when a mutating git command (`commit`/`merge`/`push`/`rebase`/`reset`/`checkout`/`switch`/`cherry-pick`/…) runs with an *implicit* cwd under `.claude/worktrees/` (KIT-T115): a drifted shell lands the commit on the agent branch. An explicit `git -C <dir>` / leading `cd <dir>` is a deliberate target and never warns. |
| `PreToolUse` (Write\|Edit\|NotebookEdit\|Bash\|PowerShell) | legacy-freeze-gate | **`legacy-freeze`** — opt-in per repo with `legacy_dir: legacy` in `.ai/config.yml` (KIT-T989): retired code kept for reference only. BLOCKS an Edit, Write or NotebookEdit of a path under that directory; a shell write of it (redirect, rm, plain mv/cp onto it, `sed -i`, a script that writes it); `git add`/`checkout`/`restore`/`rm`/`reset`/`commit` of its paths and a `git mv` OUT of it; and a write that ADDS a reference to it — a Cargo member or path dependency, an npm script, workspace or `file:` dependency, a JS/TS import, a Rust `#[path]` or `include!` — printing file and line. ALLOWS reads and `git mv <src> legacy/...` (moving IN). Exclusions: a `legacy-freeze` path glob in `.claude-kit-ignore.yaml`. Also left out of the directory: pre-write, lint and jscpd skip it, `q code\|sym\|file`, the fts side rows, code-graph and the doc tree leave it out unless `--legacy` (or a `--path` inside it) asks. |
| `PreToolUse` (Bash\|PowerShell) | branch-guard | BLOCK every way to make a second branch or checkout (KIT-D039, KIT-T082): `git switch`/`checkout` off main, `git switch -c`, `git checkout -b/-B/--orphan`, `git branch <new>` / `-m` / `-c`, `git worktree add`, and a `git clone` into a project, of a project, or of a project's remote beside it. Allowed: switching back to main/master, `checkout -- <file>`, branch listing and `-d`, `worktree list/remove/prune`, read-only git. Escape: only `[maintainer-asked-branch: <his words>]` in the command. |
| `PreToolUse` (Bash) | commit-gate | Block a `git commit` of code not tied to a ticket / plan-of-record (override `[no-log: reason]`). Shared index (KIT-T1256, KIT-T1717): every writer of a checkout shares one git index, so a commit refuses a path another live writer claims, and a bare `git commit` / `-a` refuses a staged path (a `git rm` deletion included) this writer neither claims nor adds in the same command while another writer is live; it names them in two groups and prints `git commit -m <msg> -- <your own paths>` (a pathspec commit leaves other staged paths staged). A pathspec commit of the writer's own paths passes; `[commit-foreign: <reason>]` or the `commit-foreign` ignore key lifts it. A writer's own hunks of a file that also holds another writer's unstaged lines (KIT-T1912, `lib/commit-staged-patch.mjs`): `git apply --cached <patch>`, then a bare commit with `[staged-patch: <patch>]`, which lifts these claim checks only while the index holds exactly that patch. Report-only (KIT-T1954, `lib/staged-provenance.mjs`): an allowed commit logs the staged source files whose bytes match no accepted write, committed blob, rename source or clean merge result, to `<turn-state dir>/<repo>.staged-provenance.jsonl`; read the counts with `node scripts/staged-provenance.mjs [repo]`. It refuses nothing. A check of this gate that throws is skipped and reported (KIT-T2217, `lib/check-fault.mjs`): the call is judged by the others, the agent is told the check and the error, and a `gate-check-error` kit ticket is filed. |
| `PreToolUse` + `PostToolUse` (Bash\|PowerShell) | hand-write-detect | **`hand-write-detect`** — catches a hand write of source by its EFFECT (KIT-T706, KIT-D117; check-id `source-shell-write`). Pre snapshots the repo's dirty files (status entry, mtime, size); Post diffs the snapshot. A hand-authored source file the call created, changed or deleted is printed with the Edit/Write message (Post exits 2) and joins the session's hand-write ledger; commit-gate then refuses a commit holding it until Edit or Write re-saves the file (pre-write clears the entry). Exempt: a command whose every segment leads with a generator (git, cargo and other build tools, formatters, kit verbs); build output, data files, `.ai` and writes outside the repo are not source. The command is never parsed to find the write. A change a Codex session's patch record accounts for raises no block but stays in the ledger (commit-gate says so and names the remedy). Pre takes a snapshot only of a call that can write (a reader, kit verb or build takes none, KIT-T1948); the check has the long hook limit. Ended at its limit the check refuses (compat-run, `lib/hand-write-timeout.mjs`, KIT-T1945): before the call the call does not run; after it, what changed since the snapshot is held at commit until re-saved; a snapshot left with no Post (a failed, denied or ended call; a failed call is also judged by the PostToolUseFailure wiring, new sessions only) holds what changed since it at commit, until a tool write confirms the content or, past eleven minutes, a single comparison turns it into ordinary flags; a command that cannot write is let through. The turn state lives in a per-user folder that must be a real directory the user owns. No-op on unadopted repos; any other error fails open. |
| `PostToolUse` (Bash\|PowerShell) + `SubagentStop` | crate-check | **`crate-check`** — the shared-crate watch (KIT-T1211; check-id `crate-check`). A finished `cargo check\|build\|clippy` is recorded with the crates it compiled; when it failed in a file another live writer holds uncommitted edits in (the per-writer claims of checkout-holder), the call prints that writer and file (exit 2). A subagent that ends with an edited `.rs` crate its own last covering check did not follow, or that failed, is blocked once at SubagentStop and told which crates to check. No-op on unadopted repos; fails open. |
| `PreToolUse` + `PostToolUse` (Bash\|PowerShell) | shell-writes | Records files a shell call or node script changed as this session's own in the writes ledger (KIT-T436), so commit-gate's foreign-path check (KIT-T407) passes them without `[commit-foreign]`. Pre stamps the call start; Post runs ONE `git status` and records dirty paths whose mtime is at/after the stamp. Files changed outside any session call stay foreign. No-op on unadopted repos; never blocks; fails open. |
| `PreToolUse` + `PostToolUse` (Bash\|PowerShell), `SubagentStop`, `Stop` | progress | Publish the long build a session is running to `.ai/agents-progress.jsonl` — start writes the line, completion clears it, termination sweeps the rest (KIT-T178). Never gates; always exits 0. See **Subagent progress** below. |
| `PreToolUse` (Read\|Bash\|PowerShell) | wait-poll | **`wait-poll`** — stop agents burning tokens WAITING on a build (KIT-T355; rule: `docs/wait-rule.md`, carried verbatim in every agent definition and the work/drain brief line). Counts offences per session: a Read or `cat`/`tail`/`head`/`Get-Content` of the SAME background-task `.output` file more than twice, or a `sleep`/`Start-Sleep`/`until…do sleep` loop around a check of a build or output file. Offences 1-2 WARN (stderr, exit 0); the 3rd and later BLOCK with the rule. State lives in the turn-state dir; fails open. |
| `PreToolUse` (Bash|PowerShell|Monitor) | broker-log-gate | **`broker-log-gate`** — blocks following or searching the broker logs (`tail -f/-F`, `Get-Content -Wait`, any read of `daemon-*.log` or a glob over `broker/logs` or `lanes/*/logs`) and points at `scripts/broker/wait.mjs` (one job), `watch.mjs --for landing|suite|any` (the checkout) and `broker.mjs status` (KIT-T697, KIT-T633). A one-shot read of one named job log passes. |
| `PreToolUse` (Bash|PowerShell) | broker-wait-gate | **`broker-wait-gate`** — SUBAGENTS ONLY (KIT-D115): one foreground `wait.mjs <id>` under 5 minutes is allowed; denies a second wait on a job, `watch.mjs`, `broker.mjs watch|wait`, `submit.mjs --wait`, `wait.mjs --timeout` over 300, a background broker, cargo or build-tool command (cmake, ctest, msbuild, ninja, make, gradle: a build past one 300000 ms call goes in a `Handoff` block, KIT-T1062), a sleep over 10 s, `Wait-Process`, `Wait-Job` or `timeout /t` anywhere (KIT-T1067), a Bash timeout over 300000 ms, the same submit repeated verbatim (without `--revises`), and sleep/while/until/for loops, `tail -f` or `Get-Content -Wait` around a broker call or `target/broker`. Bash|PowerShell wrappers (`bash -c`) are unwrapped. The main thread is never gated. |
| `PreToolUse` (Bash\|PowerShell) | test-exe-in-place-gate | **`test-exe-in-place-gate`** — every caller (KIT-T1802): refuses a CMake test program (an exe a CMake target built that the build folder's `CTestTestfile.cmake` names, such as `build/tests/Debug/GrooveGrid_Tests.exe`) started in place, because Windows keeps a running exe locked and every other writer's link of it then fails (LNK1168). The block prints the one command that copies the exe beside itself, runs the copy and deletes it (`scripts/broker/test-exe-copy.mjs`, the runner a held `cargo test` already uses, KIT-T1677) and its `builds --run` form for a run past 170 s. A copy (`-b2`, `.kitrun-`), a `--list-tests`, `--help` or `--version` call, a build and any other program pass; `builds --run`, `bash -c` and `eval` strings are read as commands. |
| `PostToolUseFailure` (Bash\|PowerShell) | broker-wait-release | **`broker-wait-release`** — SUBAGENTS ONLY (KIT-T739): when a failed command's output shows the broker script never started (`Cannot find module`, `command not found`, an unquoted path with a space), forgets the wait or submit the gate counted, so the agent's one real wait is not blocked as polling. Never gates; always exits 0. |
| `PreToolUse` (Bash|PowerShell) | broker-agent-tag | **`broker-agent-tag`** — SUBAGENTS ONLY (KIT-D115): inserts `--agent <id>` after `submit.mjs`/`wait.mjs`/`watch.mjs` (the job, its result and the `finished.log` line name the agent; the scripts refuse `watch.mjs` and a wait over 300 s themselves) and gives a wait `--timeout 170` plus a 180 s Bash timeout (the harness moves any foreground call to the background at 180 s). Emits `updatedInput` only. |
| `PreToolUse` (Bash|PowerShell) | build-wrap | **`build-wrap`** — the machine build budget's entry point (KIT-D135). A command whose segment runs `cargo`, `cargo-nextest` or `cargo-ndk` must carry `bin/build-shims` first on PATH (`export PATH=…;` in Bash, `$env:PATH = …;` in PowerShell) and the writer id (`CLAUDE_KIT_BUILD_WRITER`, also for `builds --run` / `--wait`); a call lacking them is blocked once with the exact command to resend and a resend that carries them passes (KIT-T1924: a hook rewriting a call's input draws auto mode's "no verdict"); the shim runs `scripts/broker/build-run.mjs`, which takes cores from the one machine-wide budget before the real tool starts. Broker calls (`submit.mjs --test "cargo t"`) are left alone; a background command is wrapped by `row-tag` in its own `updatedInput`. Never rewrites input; fails open. |
| `SessionStart` + `Stop` + `SubagentStop` + `PostToolUse` (Bash|PowerShell) | orphan-reaper | **`orphan-reaper`** — the process reaper (KIT-T697, KIT-T633, KIT-T634, KIT-T699). Ends `tail`/`grep`/`rg` processes whose parent is dead (MSYS-aware on Windows; POSIX ppid 1 or missing), and runaways left under Bash-tool shells: a python reading stdin, or a python/shell burning over half a core, older than 5 min (check-id `runaway-process`; each kill files a kit bug; claude and broker-owned processes are never touched). A hook event spawns one detached run (5 min floor); the next SessionStart prints one line per reaper that ended anything. A process with a live parent is never touched. |
| `SessionStart` | framework-pin | **`framework-pin`** — reports (KIT-D141, KIT-D157, KIT-T891). In a project that consumes a framework submodule (rapid-game) it fetches origin/main (4 s timeout, 5-minute throttle, `CLAUDE_KIT_PIN_FETCH=0` skips) and prints a `FRAMEWORK PIN` block: pin, origin/main, behind/ahead, the delta subjects (8 at most), the crates it changes and the consumer crates that may break, a conflict forecast (edit overlaps, untracked collisions, `git merge-tree` of local commits), local framework work, other consumers' pins; a `!!` line for each thing that needs the session. Writes no tree (no checkout, merge, stash or pin). Sets the submodule's own `core.hooksPath` when its tracked `.githooks/pre-push` is unwired and nothing else configures hooks there (KIT-T2230). Silent elsewhere. |
| `Stop` | kit-bug-dispatch-gate | **`kit-bug-dispatch-gate`** — a notice, never a block (exit 0): prints ONE OPEN notice per distinct set when a high or critical kit-bug ticket whose id appears in the session transcript has no Agent call naming it; the fix agent runs only inside a bill of work the maintainer signs (KIT-T699, KIT-D132). Check-id `kit-bug-dispatch`. Orient's kit-bug block lists tickets by priority, then asked count, then newest, as "N open, showing M". |
| `Stop` | prose-ask-gate | **`prose-ask-gate`** — blocks ONCE per distinct sentence when the main thread's closing reply asks the maintainer for approval, a decision or an action, or says work waits on him, in prose ("needs your say", "waiting on you", "your call", "up to you", "which one is it", "want me to", "let me know") and no questionnaire that reached him was called this turn. A closing question with options (lettered, numbered or bold items with a choosing question), a stated pick, or a "Which"/"What do you want" lead is a hard ask (KIT-T1235). The block names the phrase and files one process-failure ticket per session in the kit store (`fileProcessFailure`); a later block of the session says it was counted on that ticket and needs no new dispatch. Exempt: a subagent, a reply to his own question (soft asks only; a hard phrase — waiting on you, your call, up to you, which one is it, open for Chris — blocks there too, and `question-brief-gate` lets a questionnaire through such a turn, GG-D093), quoted words, code, past-tense or negated descriptions, a reply line under a `claude-kit-ignore-line prose-ask` marker. While the brainstorming skill is active (the newest Skill call, `lib/active-skill.mjs`), a question asking his view stands when the reply has no pick, no lettered or numbered options and no wait phrase; a "Which" lead still blocks (KIT-T1733). Phrases live in `lib/prose-ask.mjs` and `lib/option-question.mjs`. Check-id `prose-ask` (KIT-T1130, KIT-T1136, KIT-T1151, KIT-D168, GG-D088). |
| `Stop` | bare-id-gate | **`bare-id-gate`** — a warning, never a block (exit 0): when the main thread's closing reply carries a ticket, decision, lever or run id, or pastes a list of ids, it says to name the thing by what it does; a commit hash belongs only in the landing receipt (KIT-T1462). Code, quoted text, blockquotes and a receipt commit line are not read; a subagent's report is exempt. |
| `Stop` | process-failure-dispatch | **`process-failure-dispatch`** — blocks ONCE per distinct capture when the main thread ran a `cap` or `t new` command naming a process failure and made no Agent, Task or SendMessage call this turn; a process failure a gate filed itself (the question-brief audit, prose-ask) since the session's last dispatch counts the same (KIT-T1742; recorded by `fileProcessFailure` in `claude-kit-state/process-failure-filings.jsonl`, settled by a dispatch at a Stop). Check-id `process-failure-dispatch` (KIT-D168). |
| `Stop` | red-test-dispatch | **`red-test-dispatch`** — blocks ONCE per distinct report when the main thread's closing reply, or a `cap` / `t new` command of the turn, names failing tests ("3 of 7 failing", "5/6 fail", "pre-existing", "the X test is red") and the turn made no Agent, Task or SendMessage call. The block says to dispatch a fix agent per failure group, or to say in the reply that a fix agent already runs. Exempt: a subagent, a reply saying a fix agent already runs, quoted words, code, past-tense fixes ("fixed", "green", "now passes"), negated counts ("0 failed"), test-writing talk ("write the failing test first"), a reply line under a `claude-kit-ignore-line red-test-dispatch` marker, and a report whose sentence names a test on the project's red-by-design list (`.ai/red-by-design/`, one file per entry, read by `lib/red-by-design.mjs`; matched on the test's file stem or name, ignoring case and `_ - .`). Any other red in the same reply still blocks. The list is written only by `t red-by-design add <test> --decided-by <id,...> --reason "<why>" [--owner <who>]` (an entry cites a decision or ticket the store holds; adding again renews the date) and `t red-by-design remove <test>`; `t red-by-design list` prints it; orient prints a notice (to raise to the maintainer) for an entry older than 14 days (`lib/orient/red-by-design.mjs`). The list lives outside the test code, which stays unmarked. Phrases live in `lib/red-test-report.mjs`. Check-id `red-test-dispatch` (KIT-T1484, KIT-D168, KIT-T1512). |
| `Stop` | open-fault-dispatch | **`open-fault-dispatch`** — blocks ONCE per distinct sentence when the main thread's closing reply names open faults ("known faults", "the freeze is still open", "not fixed", "open bugs") or failing tests, no agent on the project's roster is live (`lib/live-roster.mjs`: an in-flight row under two hours old whose agent the harness did not stop), the turn sent no SendMessage, and no questionnaire reached the maintainer. A foreground agent that already returned does not count, and a turn opened by his question is not exempt: a status answer or a relayed report never ends the turn idle. The block says to dispatch the next fault, or to put the genuine choice in an AskUserQuestion. Exempt: a subagent, quoted words, code, negated faults ("no known faults"), "still open" with no fault noun ("the questionnaire is still open"), a test on the red-by-design list, a reply line under a `claude-kit-ignore-line open-fault-dispatch` marker. Phrases live in `lib/open-fault-report.mjs`. Check-id `open-fault-dispatch` (KIT-T1611, RDG-D194). |
| `Stop` | framework-drift-stop | **`framework-drift-stop`** — blocks ONCE per distinct set when a framework file the session wrote with Edit or Write (its transcript and its subagents') is still uncommitted (a file whose latest write is held by a commit on origin/main, authored after it, is landed whoever edits it next, `lib/framework-drift/landed.mjs`, KIT-T2167), or a framework checkout it wrote into holds commits not on origin/main. The checkouts are every `<dev>/*/<submodule>` and registered framework directory (`lib/framework-drift/discover.mjs`), read with `git --no-optional-locks`. A session that wrote no framework file is never held. The block names the files and the way to land them (back up, commit, push to the framework's main, re-pin). SessionStart lists every checkout holding such work with its age (`lib/orient/framework-drift.mjs`). Check-id `framework-drift-stop` (KIT-D202, KIT-D203, KIT-T2030). |
| `Stop` | successor-gate | **`successor-gate`** — a notice, never a block (exit 0): prints ONE OPEN notice per distinct set, per session, for work an ended WRITER left open (read-only agents never): a finished broker job unread (`RESULT READY`), a lost job, a `Handoff <id>` on an open ticket with no later dispatch citing it, a crashed/killed agent with no Handoff, a held brief. The model relays it to the maintainer; nothing is dispatched or reopened until he signs a bill of work (KIT-T718, KIT-T822, KIT-D132; reconciler `hooks/lib/handback.mjs`, wording `hooks/lib/bill-of-work.mjs`). Check-id `successor`. |
| `UserPromptSubmit` | handback-directive | **`handback-directive`** — runs the same reconciler and prints the open set as an OPEN notice, once per distinct set per session, for the model to relay; orient lists it too. It never orders a dispatch (KIT-D132). A SendMessage to the agent (resume-check) or `scripts/broker/ack.mjs` acknowledges the jobs (KIT-T822). |
| `PreToolUse` (Task\|Agent) | dispatch-guard | Gate the three dispatch shapes that burn money (KIT-T151/KIT-T176) — see **Dispatch checks** below. Blocks; fail-open; escapes are inline prompt tokens. |
| `PreToolUse` (Task\|Agent) | dispatch-label | Every delegation names its model on the call (KIT-T179, KIT-T897): the capability table's family when a job is named, and a description that starts `[Opus 5.5] …`. See **Model tags** below. Blocks with the exact value to resend; it never rewrites the call. |
| `PreToolUse` (Bash\|PowerShell\|Monitor) | row-tag | Every task row carries its owner's model (KIT-T461): a background shell or Monitor gets `[Opus 5.5] <description>` from the main thread's or the subagent's own transcript (`.meta.json` fallback), `[model?]` when unresolvable. Rewrites `description` only. |
| `PreToolUse` (Workflow) | workflow-gate | Block a Workflow script whose `agent()` calls lack `model:` or a `label:` starting with a `[Model]` tag (KIT-T461); escape `[allow-unlabelled-workflow: reason]`. A workflow's agents fire no Agent PreToolUse, so the script is the only place to enforce it. |
| `PreToolUse` (SendMessage) | resume-check | Warn when a message resumes an agent whose roster row carries no model (KIT-T461). WARNS when most of the agent's context is avoidable output (bash dumps, repeated lines, raw-log reads, polled waits), naming the avoidable lines; context size never blocks a resume (KIT-D149, KIT-D158); check-id `agent-waste`. |
| `PreToolUse` (AskUserQuestion) | question-gate | Block a non-compliant questionnaire (KIT-T086): every question must mark its recommended option on the LABEL (prefix `(Recommended)`), and — single-select — list it FIRST. Catches the lived bug of putting the marker in the option DESCRIPTION (where it never renders). Agent-discipline rule — fires regardless of `.ai/` adoption; fail-open. |
| `PreToolUse` (AskUserQuestion) | reask-gate | Block re-asking the maintainer a question another live session already asked (KIT-T448; check id `reask-gate`). A question file's `(asked) <session>` History line (from `t ask`, or stamped by this hook for every open question file a passing questionnaire restates or cites) marks it; a questionnaire that restates an OPEN question file asked by a DIFFERENT session within 7 days, with no Resolution, blocks naming the file, session and date. Override: `[re-ask: <reason>]` in the question text. Fail-open. |
| `SubagentStart` | subagent-gate-guide | **`subagent-gate-guide`** — hands every subagent of an adopted repo, whatever its type (a `general-purpose` writer has no kit agent definition), the shell forms the one-file-search and source-shell-write gates refuse and the tool to call instead: Read or the Grep tool for one file, `q` for a tree, Edit or Write for a change, and the baseline route that replaces a stash of the shared tree (KIT-T1439; text in `lib/agent-gate-guide.mjs`, also printed by the two block texts). The whole context stays under the size the harness delivers in line (`subagent-guide-size.test.mjs`, KIT-T2190). Not a gate; fail-open. |
| `SubagentStop` / `SessionStart` / `Stop` | orphan-shells | Background shells (`run_in_background`) that never wrote `[exited with code` or `[killed]` sit in the maintainer's task list with a dead timer (KIT-T455; check id `orphan-shells`, lib `orphan-shells.mjs`). **agent-roster** prints `ORPHAN SHELLS: <id> <age> <command>` for the stopped agent's never-exited shells and records them on its roster row; **orient** lists any older than 30 minutes under In-flight agents; the **flush** Stop hook warns each turn while this session has one. Fail-open. |
| `PreCompact` | flush | Force a `.ai/SESSION.md` flush before context is lost. |
| `Stop` | housekeeping + flush + sync-data | Nag if a weekly review is overdue; **flush**'s SESSION-anchor ratchet nudges once when work landed this turn but `SESSION.md` wasn't touched (KIT-T014). First it adds a dated `landed <sha> <subject> (<ids>): <push state>` line per commit of the turn (the repo's and its submodules', whoever or whatever made them) through `t session`'s writer, never rewriting the anchor (KIT-T1150); a noted commit no longer nags, a decision/note/question edit still does; **auto-commit + push `claude-kit-data`** when the centralized data repo is dirty (D-008), so a turn's `.ai/` edits persist without manual ceremony — scoped by pathspec to this project's `projects/<name>/` subtree, never tree-wide (KIT-T230). The push fetches first and replays the local commits onto the remote without touching other sessions' uncommitted files (`hooks/lib/data-sync.mjs`); an append-only `*.jsonl` conflict is the union of both sides' lines, any other conflict stops. A failed push writes `~/.claude/data-sync/alert.txt` (orient shows it as `!!` until a push lands) and blocks the Stop once (KIT-T1880). |

**Tool resolution (`lib.nodeCli`)** runs node-ecosystem linters as `node <bin.js>` —
resolving project-local first, then a global install — so a `.cmd`-shimmed global on
Windows (which `execFileSync` can't spawn) works without ever invoking a shell.
`lint`/`jscpd` are advisory and intentionally **not** gated on `.ai/` (they run in any
repo, like `pre-write`); only the enforcement hooks no-op on unadopted repos.

## Riders (`lib/riders.mjs`, KIT-T1821, KIT-D185)

A session reads its hook wiring once, at start, so a script added to `hooks.json` later never runs in a session that is
already open. A **rider** is a script that `compat-core.mjs` runs after an already-wired hook (its **carrier**) on the same
event, with the carrier's payload. Every wired line goes through the launcher, which loads the core from the published
runtime's `current`, so a rider reaches every open session in every project with no restart. `RIDERS` in `lib/riders.mjs` is
the table: event, carrier, script and an optional machine-wide throttle (`everyMs`). A rider is **never** listed in
`hooks.json`: a line that names one exits at once, so a session that loaded such a line records nothing twice. A carrier must
be wired exactly once for its event with no matcher (`hooks/riders.test.mjs` checks it). Riders run only under Claude, and an
excluded tree runs none.

| Event | Carrier | Rider | Does |
|---|---|---|---|
| `SessionStart`, `UserPromptSubmit`, `PostToolUse`, `Stop` | `orient`, `capture-prompt`, `broken-crate-notice`, `flush` | `web-ui-ensure` | Keeps the kit web UI up while any session or agent runs (`lib/web-ui.mjs`, `server/resident.mjs`): marks the machine active and starts the server (port 4319, the data API), detached and hidden, when no live one holds the lease; also starts the Vite page server on 127.0.0.1:5173 from the live kit checkout (`lib/vite-dev.mjs`, the page to open: an edit to `ui/src` shows at once) unless 5173 already answers, and the resident server ends it when it ends. |
| `UserPromptSubmit`, `PostToolUse` | `capture-prompt`, `broken-crate-notice` | `asked-capture` | Records the questions Chris writes, mid-turn ones included. |
| `Stop` | `flush` | `asked-gate` | Blocks once when a recorded question ends the turn with no answer. |
| `UserPromptSubmit` | `capture-prompt` | `reply-shape-notice` | States the closing-reply shape on every prompt, before the reply is written: the first line answers, no headings, about the project's line ceiling, commit lists elsewhere. Silent for a subagent, a reply he asked to expand, a slash-command turn and a `closing-reply` exclusion (KIT-T1944). |
| `UserPromptSubmit` | `capture-prompt` | `habit-reminder-notice` | A session refused twice or more by `one-file-search`, `store-grep` or `source-shell-write` gets one line naming the habit's replacement on its next prompt, once per further refusal; subagent refusals are not counted (KIT-T1720). |
| `UserPromptSubmit` | `capture-prompt` | `check-fault-notice` | Tells the session about a check that threw where no channel reached the agent, at a stop or a compaction (`lib/check-fault.mjs`, KIT-T2218). |
| `Stop` | `flush` | `closing-reply-gate` | Holds once a closing reply that is sectioned or whose first line misses his question; prints the shortening (KIT-T1888). A reply over the ceiling (120 words, 8 lines, 5 bullets) is only nudged toward concision on stderr, never held (KIT-D189). |
| `Stop` | `flush` | `idle-stop-gate` | Holds once a stop with a `loop_rulings` decision in force, no live agent and no wakeup in the turn (KIT-T1889). |

## Dispatch checks (`dispatch-guard`)
A delegation's cost is decided at ONE choke point — the Agent/Task dispatch — so every
dispatch rule is enforced there. Each check is independent (own escape token, own
exclusion key) and every one is a **block**, per the halts-not-warnings contract; all three
fail open on a malformed payload or an unreadable file.

| Check-id | Blocks | Escape token |
| --- | --- | --- |
| `dispatch-ladder` | The **silent fable inherit** (KIT-T151): no `model` on the call (kit agents carry none, KIT-D080) and the session transcript's latest turn is fable. An explicit family — fable included — always passes; a named family is a deliberate choice. | `[allow-fable: <reason>]` in the prompt, or `CLAUDE_KIT_ALLOW_FABLE=1` |
| `cold-worktree-build` | ANY worktree dispatch — `isolation: "worktree"` or a hand-made worktree named in the brief — in any adopted repo (KIT-T176, KIT-D074). Every project keeps ONE checkout on main; a provisioned `CARGO_TARGET_DIR` does not lift it. Fix: drop the isolation and run in the main checkout. | `[maintainer-asked-worktree: <his words>]` in the prompt |
| `shared-tree-dispatch` | A READ/WRITE dispatch beside an in-flight writer in the same checkout (KIT-T1114; tree-scoped by KIT-T177): it must declare `[paths: a, b]` (alone it needs none; `[paths: *]` is not a declaration) and is refused only when they overlap an in-flight writer's `paths`. Any number of writers share a checkout; the per-file and per-build collisions are refused at write time by `holder-beat.mjs` (one file, one writer; no write into a running build's crate, retry after it). Read-only dispatches never count and are never blocked: built-in Explore/Plan/claude-code-guide, a definition whose `tools:` grants no Edit/Write/NotebookEdit/MultiEdit and no `*` (plugin, project, user), or `[read-only: <reason>]` in the prompt (logged as `readOnly` on the roster row). Unknown and all-tools types are writers. The checkout is `[tree: <absolute path>]` in the prompt, else a repo root the brief names, else the session's; the count reads non-terminal `.ai/agents.jsonl` rows younger than 2h with the same `targetRoot`, not `isolation: worktree`. A pre-KIT-T177 row has no `targetRoot` and counts. | `[maintainer-asked-parallel: <his words>]` in the prompt (lifts an overlap) |
| `tree-project-dispatch` | A writer whose `[tree: X]` is another registered project's checkout while the brief cites no ticket of that project (KIT-T1114). A checkout inside the session's own, an unregistered root and a read-only dispatch pass. | `[maintainer-asked-tree: <his words>]` in the prompt |

## Model tags (`dispatch-label` + `model-tag.mjs`, KIT-T179, KIT-T897)
A delegation's model decides what it costs, and it was invisible everywhere the delegation was
watched — the native activity line reads `general-purpose  Build CRX-T024 admin foundation`,
with no tier in it, so a mis-tiered or silently-inherited dispatch looks exactly like a correct
one until the bill lands. `dispatch-label` requires the description to read
`[Opus 5] Build CRX-T024 admin foundation`, so the line shows it, and the same tag rides the roster
into orient and the `shared-tree-dispatch` block message.

- **Resolution** (`model-tag.mjs`, the one implementation — `dispatch-guard` imports it):
  explicit `model` on the call (a family) → a project-local definition's `model:` line (kit agents
  carry none) → the session model from the transcript. Indeterminate resolves to `''` and nothing is required; a guessed
  tier would be worse than no tier.
- **Display names are derived, never tabled** (KIT-T337): `claude-opus-5-5` -> `Opus 5.5`,
  `claude-haiku-4-5-20251001` -> `Haiku 4.5`; provider prefixes and date suffixes are ignored. The
  only map is the kit config's `dispatch.aliases` (family -> newest full id, e.g. `opus` -> `claude-opus-5-5`),
  so a retargeted alias is one config line. An unknown value passes through **verbatim**.
- **One form on every dispatch**: adopted, unadopted or no repo, either tool name, background or
  not. A leading model tag the caller wrote (`[opus]`, `[claude-opus-5-5]`, `[local-qwen]`, a stale
  `[Opus 5]`) is blocked, and the block names the resolved model's tag to resend. `model: inherit` in a
  definition resolves to the session model. Not hookable: SendMessage resumes and Workflow `agent()` calls (no Agent
  PreToolUse event). Test per path: `hooks/dispatch-label.test.mjs`.
- **Never a rewrite** (KIT-T897): a hook that changes a call after review makes auto mode's classifier refuse the
  call and its sibling calls, so the hook blocks (exit 2) and prints the exact value. The no-wait rule of a
  patch-worker lives in `agents/patch-worker.md`, not in an appended prompt.
- A call already in the form passes untouched; an author's own non-model bracket prefix (`[CRX-T024] …`) stays
  after the tag, and `agent-roster` strips the tag back off before storing the task label so the roster keeps
  model and task in separate fields.

## Subagent progress (`progress`, KIT-T178)
A subagent running `cargo build` streams nothing: the tool call is one opaque block, and the
only way anyone answered "compiling or hung?" was tasklist/rustc forensics from the main
thread (three complaints in one day, 2026-08-04). `progress.mjs` makes it a file instead.

- **Store:** `.ai/agents-progress.jsonl`, append-only JSONL collapsed on read — the roster's
  shape (KIT-T014/KIT-D024), for the same reason: concurrent writers can't corrupt each
  other and one bad line can't poison the file. Machine-local live state, so it is
  **gitignored** — a "running" line from another machine would be a lie, not history.
- **Key:** the roster's `agent_id` wherever one exists, so a progress line joins the
  delegation that owns it. A subagent's Bash payload carries no handle, but its transcript is
  `…/subagents/agent-<AGENT_ID>.jsonl` and that id is byte-identical to the roster's.
- **Matcher:** per-ecosystem (`ECOSYSTEMS` in `progress-store.mjs`) — adding npm/gradle/bazel
  is one row there and nothing else. v1 ships cargo (`build|check|test|clippy`), the
  ecosystem whose cold builds produced the complaint.
- **Clearing** has three independent chances — PostToolUse, SubagentStop/Stop sweep, and a 2h
  staleness window in the reader — because a permanently-stuck "compiling" line is worse than
  no line at all.
- **Consumer:** orient's in-flight listing renders `— running: cargo test (6m)`, and shows a
  build whose dispatch row hasn't been written yet as `[running]`. An agent that is
  demonstrably compiling is no longer flagged `UNCOLLECTED`.

**Event coverage — VERIFIED, not assumed** (the KIT-T177 lesson). Measured 2026-08-04 from
inside a live delegated subagent on Windows:

| Question | Verdict | How |
| --- | --- | --- |
| `PreToolUse(Bash)` fires in a subagent session? | **yes** | `query-gate` blocked a grep issued by the subagent; 41 further `PreToolUse:Bash` events recorded on sidechain turns across 258 transcripts |
| `PostToolUse` fires in a subagent session? | **yes** | `lint.mjs` appended a `~/.claude/maintenance-gaps.log` row naming a file the subagent had just written |
| `PostToolUse(Bash)` specifically? | **yes** | `git-pull-hydrate` (registered on that matcher alone) hydrated the SQLite cache 3s after a subagent Bash call matching its pattern |
| Does a subagent SEE its own PostToolUse hook output? | **no** | the gap-log row proves the hook ran, yet no stderr reached the agent — which is why sidechain transcripts record zero `PostToolUse` events |

The last row is why this design writes a FILE rather than emitting a message: inside a
subagent, PostToolUse stderr goes nowhere. Residual: `Stop`/`SubagentStop` delivery is not
guaranteed for every dispatch shape (KIT-T177 found roster rows with no terminal event), which
is what the staleness window covers.

## Rules
- **Opt-in-aware:** first thing each hook does is `exit 0` unless `.ai/` (or a
  project ROADMAP) is present. Global install must never punish unadopted repos.
- **Fail-open on parse errors** — a malformed payload must not wedge the session.
- **Least surprise:** block only on hard violations; warn (stderr, exit 0) otherwise.
- **Testing a hook:** each hook has `hooks/<name>.test.mjs`, which spawns it against throwaway state; run that file by
  name (`node hooks/<name>.test.mjs > <scratchpad>/<name>.txt 2>&1`, then Read it). A subagent never runs a hook by hand
  with typed stdin (check `hook-entry-run`, KIT-T1357, KIT-T1650): assert a block's text in the test, or import the
  `hooks/lib` function that builds it. Saved test logs in one folder are searched with `q code <text> --dir <folder>`;
  the Grep tool takes one file.
- Wired into `~/.claude/settings.json` via `user-config/settings.recommended.json`;
  installed/symlinked by `bootstrap.sh`.

## Hook contract (full text; the global contract keeps a pointer here)
Portable Node enforcement hooks (from claude-kit) gate Write/Edit (code quality), `git commit` (work-log), SessionStart
(orientation), PreCompact/Stop (flush); opt-in-aware — each no-ops unless the repo has `.ai/`, and inert under any registry
`excluded` root (KIT-T447): no hooks, and `q`/`cap`/`t` refuse there — do not route around it.
- **Never bypass a hook. Never loosen one without explicit approval.** A block gets a root-cause fix, not a weakened check.
- A payload-reading hook reads stdin robustly and **fails open** on a parse error.
- Surface a hook's warning (exit 0 + stderr) to the user in the next response.
- **Halts in anything but exclusions.** Every gate keeps its hard block by default; the ONLY non-halt path is an explicit,
  documented exclusion. On an apparent false-positive block, STOP and discuss before adding one (per-check, per-path, with a
  stated reason).
- Two exclusion surfaces, both dependency-free + fail-open: `.claude-kit-ignore.yaml` (project root; `check-id → [path globs]`,
  `'*'`/`all` = every check) and in-source `claude-kit-ignore-*` comment markers (file / start…end / line forms). Every gate
  footer names its check-id and both surfaces.
- **A block is satisfied, never routed around (KIT-D147, KIT-D148).** The turn that hits a block fixes its cause for good:
  satisfy it as written; when the block misfired or lacks a printout, ticket it and dispatch the fix agent (KIT-D145); remove
  the session-side cause. An end-around is allowed only to repair that block itself. Before the first call to a gated tool
  (Agent, AskUserQuestion) read `q gates agent` / `q gates question`: every requirement and exact tag form, derived from the
  gate code.
- **Triage every block: process failure, kit bug, known kit bug with the fix in progress, or gate too strict? (KIT-D154, GG-D053, KIT-D190).** On ANY hook
  block, the next reply says which it was, before anything else; a message carrying a questionnaire (a resend included) is never
  that reply: it holds only the decision, and the triage waits for the first reply after the dialog (KIT-D204). Process failure (you broke a rule the gate enforces): ticket
  the root cause plus a prevention that stops the recurrence, in the claude-kit store by default (KIT-D191). Kit bug (the gate misfired, missed or printed too little):
  ticket it and dispatch the fix agent the same turn (KIT-D145). Known kit bug, fix in progress: name the open ticket id and
  the agent working it; no new ticket, no new dispatch. Gate too strict (the block stopped reasonable work): satisfy it as
  written and run `gate-strictness mark <check-id> stopped "<what it stopped>"`; `gate-strictness report` lists the checks that
  repeatedly stopped reasonable work as loosen candidates, and loosening goes to the maintainer first. Every gate block text
  ends with this line; every dispatched agent inherits it. Every hook block is recorded with its check id (compat-core.mjs,
  lib/gate-strictness.mjs).
- `.claude-tooling-ok` silences missing-tool warnings per project.

## Pausing the checks (KIT-D248)
Only the maintainer pauses the checks, by a prompt he types that opens with "Pause the checks for 30 minutes"; "Resume the
checks" ends the pause early. It holds in every session, for 120 minutes at most (also when no length is named), and ends by
itself or when the hook service restarts. No agent command starts one.

## Exclusions — `.claude-kit-ignore.yaml` + in-source markers (KIT-T051)
Philosophy: **halts in anything but exclusions.** Every gate keeps its hard block by
default — the ONLY non-halt path is an explicit, documented exclusion. No check is
softened (magic numbers, `SELECT *`, file length, etc. all STAY blocks). The escape hatch
exists so a genuine false positive (or a generated tree the rule doesn't apply to) has an
obvious, committed way out. Every block/warn message ends with `excludeFooter(<check-id>)`,
which names the id and shows BOTH surfaces below. Both are **dependency-free** (tolerant
line-scan, no YAML dep) and **fail-open** (a malformed ignore file → no exclusions, never a
wedged write).

**1. Path globs — `.claude-kit-ignore.yaml` at the project root.** A map of `check-id →
[glob, ...]`; a `'*'` (alias `all`) key excludes from EVERY check. Globs are repo-root-
relative and support `**` (any depth), `*` (within a segment), `?`. Template:
`.claude-kit-ignore.yaml.example`.

```yaml
magic-numbers:
  - tools/asset-preview/**
  - "src/**/geometry/**"
file-length:
  - "src/generated/**"
"*":
  - vendor/**
```

**2. In-source markers** — exclude a code BLOCK or LINE in the file's own comments
(`//`, `#`, or `--` styles):

| Marker | Scope |
| --- | --- |
| `// claude-kit-ignore-file  <id\|all>` | the whole file |
| `// claude-kit-ignore-start <id\|all>` … `// claude-kit-ignore-end` | the lines between |
| `// claude-kit-ignore-line  <id\|all>` | the next line |
| `someCode();  // claude-kit-ignore <id\|all>` | that one line (trailing) |

A marker may name **several ids**, comma-separated (`// claude-kit-ignore-file magic-numbers,
todo-markers`), and may carry free prose after them (`// claude-kit-ignore-file magic-numbers —
shader constants`). Only the comma-joined run is read as ids, so prose can never become one
(KIT-T111). On an **Edit**, markers are resolved against the POST-EDIT file text, not the
payload fragment — an edit inside an existing `ignore-start`/`-end` block, or in a file whose
line 1 carries `ignore-file`, is excluded exactly as a whole-file Write would be (KIT-T155).

**File classes skipped outright** (no check applies): data/config (`json`, `yaml`, `toml`,
`ini`, `conf`, `env`, …), markup (`html`, `svg`), plain CSS, infra basenames (`Dockerfile`,
`Makefile`, `Procfile`), and **patch/diff files** (`*.patch`, `*.diff`) — a patch body quotes
the source lines it changes, so it is not authored source (KIT-T231).

**Check-ids** (named in every gate message, so you always know which key to use):

| Gate | Check-ids | Exclusion level |
| --- | --- | --- |
| `pre-write` | `todo-markers` · `dead-code` · `magic-numbers` · `select-star` · `sql-injection` · `file-length` · `broken-doc-links` | path glob **and** in-source markers (line/block for `magic-numbers`; whole-file for `file-length`) |
| `query-gate` | `store-grep` · `source-discovery` · `one-file-search` | path glob (on a path-ish command arg) |
| `store-shell-gate` | `store-shell-write` | path glob matched against the store path written |
| `source-shell-gate` | `source-shell-write` | path glob matched against the source path written |
| `tree-delete-gate` | `tree-delete` | path glob matched against the deleted path |
| `pre-write` (patch worker) | — (no exclusion: a patch worker's Write is confined to the temp dir) | none |
| `jscpd` | `duplication` | path glob |
| `lint` | `lint` | path glob |
| `commit-gate` | `commit-log` | path glob (an excluded code path doesn't require a citation) |
| `commit-gate` | `crate-test-coverage` | path glob matched against the Rust source file: new public functionality (a pub fn, struct, enum, trait or union, or an impl header, outside the test module) in a crate that keeps a `test-map.json` is refused unless the map lists an existing covering test for that file; `[no-test: <reason>]` in the message also clears it (KIT-T2025). Also: a committed file that Rust source embeds (`include_str!`, `include_bytes!`, `include!`; glob matched against that file) touches the embedding crate, map or none, and is refused until the message says `[tested: <crate>, ...]` after running the named targeted test, or `[no-test: <reason>]` (KIT-T2259) |
| `license-guard` | `license-guard` | path glob (an excluded path skips the dep-name check for local/vendored deps) |
| `upstream-gate` | `upstream-policy` | path glob matched against the target `owner/repo` (`- bevyengine/bevy`); the trailing marker `# claude-kit-ignore upstream-policy` in the command also clears it |
| `upstream-gate` | `push-pin` | path glob matched against the submodule path: a push whose HEAD points a submodule at a commit its remote lacks (KIT-T1363) |
| `upstream-gate` | `push-drift` | path glob matched against the submodule path: a push while the checked-out submodule differs from the commit HEAD records (unpushed work, an uncommitted or staged pin, a checkout behind); names the order submodule push, pin commit, push (KIT-T1447); the trailing marker `# claude-kit-ignore push-drift` in the command also clears it |
| `question-gates` | (each gate's own id) | the one wired hook for a questionnaire (KIT-T1451): runs question-gate, reask-gate, ids-described-gate, question-grounded-gate, question-brief-gate, decision-gate and question-wait-gate (KIT-T1480: a recommended option or the summary offering to accept a wait over 60 seconds needs `[wait-checked: ...]`; id `question-wait`) and question-bundle-gate (KIT-T1515: an option label that bundles several decisions, "Accept all four" or "All of the above", lists its parts and the summary names each; `[bundle-checked: ...]` clears it; id `question-bundle`) and speaker-names-gate (KIT-T1624: in a project whose store holds the speaker-names decision, the question text, option labels and option descriptions name the parties "Chris" and "Claude", never you, I or we; quoted words and code pass; id `speaker-names`, path glob matched against the project root) and question-standalone-gate (KIT-D182, KIT-T1741: the dialog makes sense alone, each question line names what is decided in plain words and each option description says what it does on a concrete example; id `question-standalone`) as separate processes and refuses once with every failure; the gates keep their own ids and exclusions |
| `wait-poll` | `wait-poll` | path glob matched against the output file (reads) or the cwd (sleep loops); the trailing marker `# claude-kit-ignore wait-poll` in the command also clears it |
| `broker-wait-gate` | `broker-wait` | path glob matched against the checkout root; the trailing marker `# claude-kit-ignore broker-wait` in the command also clears it. |
| `test-exe-in-place-gate` | `test-exe-in-place` | path glob matched against the exe's path relative to its repo root. |
| `resume-check` | `agent-waste` | path glob matched against the checkout root. |
| `dispatch-guard` | `handoff-before-replace`, `agent-waste` | a dispatch citing a ticket whose wasteful agent left no `Handoff <agent>` block (Jobs:, State:, Next:, Files:) in its Notes is blocked (escape `[handoff-waived: <reason>]`); every dispatch warns about agents whose context is mostly avoidable output (KIT-D149). |
| `broker-log-gate` | `broker-log` | path glob matched against the broker log path; the trailing marker `# claude-kit-ignore broker-log` in the command also clears it |
| `orphan-reaper` | `runaway-process` | path glob matched against the runaway's process name (`python.exe`), exempting it from the runaway reap |
| `kit-bug-dispatch-gate` | `kit-bug-dispatch` | path glob matched against the ticket id (`- "KIT-T801"`) |
| `successor-gate` | `successor` | path glob matched against the ticket id (`- "KIT-T801"`) |
| `prose-ask-gate` | `prose-ask` | path glob matched against the project root (`- "."`) |
| `asked-gate` | `asked-answer` | path glob matched against the project root (`- "."`); a recorded question of Chris's with no answer attached blocks the stop once (KIT-T1821) |
| `asked-capture` | `asked-capture` | path glob matched against the project root (`- "."`); records the questions Chris writes: UserPromptSubmit and every tool call (KIT-T1821) |
| `bare-id-gate` | `bare-ids` | path glob matched against the project root (`- "."`) |
| `process-failure-dispatch` | `process-failure-dispatch` | path glob matched against the project root (`- "."`) |
| `red-test-dispatch` | `red-test-dispatch` | path glob matched against the project root (`- "."`) |
| `open-fault-dispatch` | `open-fault-dispatch` | path glob matched against the project root (`- "."`) |
| `framework-drift-stop` | `framework-drift-stop` | path glob matched against the project root (`- "."`) |
| `closing-reply-gate` | `closing-reply` | path glob matched against the project root (`- "."`); ceilings from `.ai/config.yml` `closing_reply_max_words`, `_max_lines`, `_max_bullets` (KIT-T1888) |
| `idle-stop-gate` | `idle-stop` | path glob matched against the project root (`- "."`); loops from `.ai/config.yml` `loop_rulings: [ID]` (KIT-T1889) |
| `quiet-hours-gate` (run by `question-gates`) | `quiet-hours` | path glob matched against the project root (`- "."`); window from `.ai/config.yml` `quiet_hours` (default `23:00-09:00`, `off` disables), `[emergency: <why>]` in a question passes unless `quiet_hours_emergency: false` (KIT-T1889) |
| `request-gate` | `request-capture` | repo-wide glob over `.ai/` disables the gate (like `capture.enabled: false`) |
| `worktree-guard` | `worktree-stash` · `worktree-cwd` | path glob matched against the target checkout (`- "**"` disables a check for the repo); prefer the inline `[allow-stash:]` token for a one-off |
| `tree-liveness` | `tree-liveness` | path glob matched against the edited file (`- "**"` disables the check); prefer the inline `[allow-live-tree:]` token for a one-off |
| `dispatch-guard` | `dispatch-ladder` · `cold-worktree-build` · `shared-tree-dispatch` | path glob matched against the REPO ROOT (`- "**"` disables a check for the repo); prefer the inline prompt token for a one-off |

**lib helpers** (`hooks/lib.mjs`): `loadIgnoreConfig(root)` → `{ checkId: globs[] }`;
`pathExcluded(root, checkId, filePath)` → bool; `markerExcludedLines(source, checkId)` →
`{ wholeFile, lines:Set }`; `excludeFooter(checkId)` → the uniform footer string.

> Status: **fully ported to Node** — `lib`, `orient`, `commit-gate`, `flush`, `pre-write`,
> `lint`, `jscpd`, `housekeeping`. The hooks layer is Node-only; no bash hooks remain.
> Wired via `user-config/settings.recommended.json` + `bootstrap.sh`. Verified against
> mock payloads; the port fixes the bash bugs (const-skip, Windows backslash paths, the
> `python - <<heredoc` stdin bug that silently disabled lint/jscpd, and a gap-dedup key
> that never matched).
